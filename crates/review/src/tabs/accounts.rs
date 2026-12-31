//! Les comptes de toutes les clés, les posts qu'elles suivent, et
//! la publication (SV-372), comme la page « Comptes » du site : les vues
//! Publier et File d'attente de Diffusion (SV-409). Ce qu'ils savent vit
//! ici ; les vues se dessinent dans `view.rs`, `compose.rs` et
//! `queue.rs`, le site Svarog de Connexions dans `site.rs`.
//!
//! **La fenêtre ne s'arrête jamais pour un connecteur ni pour le site** : la
//! lecture, l'envoi et la suppression partent sur le runtime ([`Relay`]),
//! et chaque image lit seulement s'ils sont rentrés. Les clés sont celles
//! des chiffres : les vues les relisent à leur première visite et après chacun
//! de leurs changements ; ensuite, au bouton Actualiser, et après chaque
//! envoi ou suppression, qui changent la liste des posts.

mod compose;
mod consent;
mod form;
mod queue;
mod site;
mod view;

use std::fmt;
use std::future::Future;
use std::path::PathBuf;
use std::sync::Arc;

use egui::Ui;

use crate::buffer::{Pending, Polled, Relay};
use crate::connector::{self, ConnectorError, Keychain};
use crate::insight::Link;
use crate::publish::{self, Desk, Queued, Sending, Sent, SiteConfig, SiteRefusal, Uploader};
use form::Form;

use super::broadcast::fresh;

/// Les comptes, la publication et les posts.
pub struct Accounts {
    relay: Relay,
    uploader: Arc<dyn Uploader>,
    site: SiteConfig,
    /// Vrai si le réglage du site a changé depuis qu'il a été rendu à
    /// écrire.
    site_changed: bool,
    /// L'adresse et la clé du PC en train d'être saisies dans Réglages.
    site_draft: (String, String),
    site_refusal: Option<SiteRefusal>,
    desk: Option<Desk>,
    /// L'heure de la lecture du bureau montré.
    read_at: i64,
    reading: Option<Pending<Desk>>,
    sending: Option<Pending<(Sent, Vec<Link>)>>,
    /// Les posts publiés d'ici, reliés à leur projet, que l'Analyse n'a
    /// pas encore pris (SV-435).
    links: Vec<Link>,
    deleting: Option<Pending<Result<(), ConnectorError>>>,
    form: Form,
    /// Ce que le dernier geste a donné : vrai s'il a réussi.
    told: Option<(bool, String)>,
    /// Le compte des changements de clés que le bureau dit.
    seen: Option<u64>,
    /// Les extensions dont un premier envoi est confirmé (SV-498).
    consent: consent::Consent,
}

impl fmt::Debug for Accounts {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Accounts")
            .field("site", &self.site)
            .field("desk", &self.desk)
            .finish_non_exhaustive()
    }
}

impl Accounts {
    /// Les comptes, dont `relay` fait partir les appels à Buffer et
    /// `uploader` les dépôts sur le site que `site` règle.
    #[must_use]
    pub fn new(relay: Relay, uploader: Arc<dyn Uploader>, site: SiteConfig) -> Self {
        let site_draft = (site.address().to_owned(), String::new());
        Self {
            relay,
            uploader,
            site,
            site_changed: false,
            site_draft,
            site_refusal: None,
            desk: None,
            read_at: 0,
            reading: None,
            sending: None,
            links: Vec::new(),
            deleting: None,
            form: Form::default(),
            told: None,
            seen: None,
            consent: consent::Consent::default(),
        }
    }

    /// Ajoute `file` à la publication en cours.
    pub(super) fn add_file(&mut self, file: PathBuf) {
        if !self.form.files.contains(&file) {
            self.form.files.push(file);
        }
    }

    /// `caption` en légende de la publication en cours (SV-473).
    pub(super) fn caption(&mut self, caption: String) {
        self.form.caption = caption;
    }

    /// Les noms des comptes connus, sans doublon : les chaînes de
    /// l'onglet Générer (SV-473).
    pub(super) fn names(&self) -> Vec<String> {
        let accounts = self.desk.iter().flat_map(|desk| &desk.accounts);
        let names: std::collections::BTreeSet<String> =
            accounts.map(|account| account.name.clone()).collect();
        names.into_iter().collect()
    }

    /// La vue Publier, sur `keys` et le compte de leurs changements ; un
    /// fichier déposé sur la fenêtre y entre dans la publication.
    pub(super) fn show_publish(&mut self, ui: &mut Ui, keys: (&Keychain, u64)) {
        self.prepare(keys);
        self.form.drop_files(ui);
        view::publish(ui, self, keys.0);
    }

    /// La vue File d'attente, sur `keys` et le compte de leurs changements.
    pub(super) fn show_queue(&mut self, ui: &mut Ui, keys: (&Keychain, u64)) {
        self.prepare(keys);
        view::queue(ui, self, keys.0);
    }

    /// Le bureau gardé à la dernière visite, lu à `at` sur les clés de
    /// rang `revision` (SV-416) : montré tout de suite, et relu à la visite
    /// seulement s'il n'est plus frais.
    pub(super) fn restore(&mut self, (desk, at): (Desk, i64), revision: u64) {
        if fresh(at, self.relay.now()) {
            self.seen = Some(revision);
        }
        self.desk = Some(desk);
        self.read_at = at;
    }

    /// Le bureau montré, et l'heure de sa lecture.
    pub(super) fn desk(&self) -> Option<(&Desk, i64)> {
        self.desk.as_ref().map(|desk| (desk, self.read_at))
    }

    /// Les posts publiés d'ici depuis la dernière fois, reliés à leur
    /// projet.
    pub(super) fn take_links(&mut self) -> Vec<Link> {
        std::mem::take(&mut self.links)
    }

    /// Le réglage du site Svarog à écrire, s'il a changé depuis la
    /// dernière fois.
    pub(super) fn take_site(&mut self) -> Option<&SiteConfig> {
        std::mem::take(&mut self.site_changed).then_some(&self.site)
    }

    /// Ce qui est rentré ; une lecture si les clés ont changé depuis la
    /// dernière.
    fn prepare(&mut self, (keys, revision): (&Keychain, u64)) {
        self.collect(keys);
        if self.seen != Some(revision) && self.reading.is_none() {
            // Le bureau gardé d'une ouverture passée est aux mêmes clés ;
            // celui d'avant un changement de clés ne l'est plus.
            if self.seen.replace(revision).is_some() {
                self.desk = None;
            }
            self.refresh(keys);
        }
    }

    /// Fait partir la lecture des comptes et des posts.
    fn refresh(&mut self, keys: &Keychain) {
        if keys.is_empty() {
            return;
        }
        let (connectors, keys) = (self.relay.connectors().clone(), keys.clone());
        self.reading = Some(self.relay.launch(connector::desk(connectors, keys)));
    }

    /// Fait partir la publication saisie, ou dit ce qui la refuse.
    fn publish(&mut self, keys: &Keychain) {
        let known = self.desk.as_ref().map(|desk| desk.accounts.as_slice());
        let checked = self.form.request(self.relay.now()).and_then(|request| {
            let chosen = request
                .chosen(known.unwrap_or_default())
                .map_err(|refusal| refusal.to_string())?;
            let accounts = chosen.into_iter().cloned().collect();
            Ok(Sending {
                request,
                accounts,
                keys: keys.clone(),
                site: self.site.clone(),
            })
        });
        match checked {
            Ok(sending) if self.consent.holds(&sending, self.relay.connectors()) => {
                self.told = None;
            }
            Ok(sending) => {
                let file = sending.request.files.first().cloned();
                let connectors = self.relay.connectors().clone();
                let work = publish::send(connectors, Arc::clone(&self.uploader), sending);
                self.sending = Some(self.relay.launch(linked(work, file)));
                self.told = None;
            }
            Err(refusal) => self.told = Some((false, refusal)),
        }
    }

    /// Fait partir la suppression de `post`, par son connecteur.
    fn delete(&mut self, keys: &Keychain, post: &Queued) {
        let plugged = self.relay.connectors().get(&post.connector);
        let key = keys.of(&post.connector).get(post.key).cloned();
        let (Some(plugged), Some(key)) = (plugged, key) else {
            return;
        };
        let (connector, id) = (Arc::clone(&plugged.connector), post.id.clone());
        let work = async move { connector.delete(&key, &id).await };
        self.deleting = Some(self.relay.launch(work));
    }

    /// Ce qui est parti, s'il est rentré.
    fn collect(&mut self, keys: &Keychain) {
        match rendered(&mut self.reading) {
            Polled::Done(desk) => {
                let kept = desk.over(self.desk.take());
                // Un bureau gardé après une panne garde son heure.
                if !kept.packs.iter().all(|pack| pack.error.is_some()) {
                    self.read_at = self.relay.now();
                }
                self.desk = Some(kept);
            }
            Polled::Lost => self.told = Some(lost("la lecture")),
            Polled::Waiting => {}
        }
        let told = match rendered(&mut self.sending) {
            Polled::Done((sent, links)) => {
                self.links.extend(links);
                Some(self.form.sent(&sent))
            }
            Polled::Lost => Some(lost("l'envoi")),
            Polled::Waiting => None,
        };
        let told = told.or_else(|| match rendered(&mut self.deleting) {
            Polled::Done(Ok(())) => Some((true, "Post supprimé.".to_owned())),
            Polled::Done(Err(error)) => Some((false, format!("Suppression refusée : {error}"))),
            Polled::Lost => Some(lost("la suppression")),
            Polled::Waiting => None,
        });
        // Un envoi ou une suppression changent la liste des posts.
        if told.is_some() {
            self.told = told;
            self.refresh(keys);
        }
    }
}

/// L'envoi `work`, puis le lien de chacun de ses posts au fichier
/// publié `file` et à son projet, lu sur le runtime : la fenêtre n'attend
/// pas le disque.
async fn linked(work: impl Future<Output = Sent>, file: Option<PathBuf>) -> (Sent, Vec<Link>) {
    let sent = work.await;
    let links = file.map_or_else(Vec::new, |file| {
        sent.posts
            .iter()
            .map(|post| Link::new(post.clone(), &file))
            .collect()
    });
    (sent, links)
}

/// Ce que `pending` a rendu ; il n'attend plus rien une fois rentré.
fn rendered<T>(pending: &mut Option<Pending<T>>) -> Polled<T> {
    let Some(polled) = pending.as_mut().map(Pending::poll) else {
        return Polled::Waiting;
    };
    if !matches!(polled, Polled::Waiting) {
        *pending = None;
    }
    polled
}

/// Ce qu'on dit d'un appel mort sans rien rendre : le runtime s'arrête.
fn lost(what: &str) -> (bool, String) {
    (false, format!("{what} n'a rien rendu"))
}
