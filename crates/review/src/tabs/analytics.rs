//! Les chiffres des comptes Buffer (SV-370), comme l'accueil du site les
//! montre : la Vue d'ensemble de Diffusion (SV-409). Ce qu'ils savent vit
//! ici : les clés, la période, la dernière relève et celle qui est
//! partie ; la vue se dessine dans `view.rs` et `cards.rs`, ses graphiques
//! dans `charts.rs` (SV-425), les clés de Connexions dans `keys.rs`, leur
//! trousseau dans `vault.rs`, et les connecteurs de Réglages › Comptes dans
//! `linked.rs` (SV-495).
//!
//! **La fenêtre ne s'arrête jamais pour un connecteur** : la relève part sur le
//! runtime ([`Relay`]), et chaque image lit seulement si elle est rentrée.
//! Elle part d'elle-même à la première visite de la vue, et après chaque
//! changement de clés ; ensuite, au bouton Actualiser. Buffer ne
//! rafraîchit ses chiffres qu'une fois par jour, et chaque requête entame
//! le quota de la clé : rien ne relève tant qu'on ne regarde pas.

mod apiless;
pub(crate) mod axis;
mod bars;
mod cards;
mod charts;
mod closed;
mod consent;
mod curve;
pub(crate) mod figures;
mod keys;
mod linked;
mod posts;
mod share;
mod study;
mod vault;
mod view;
mod words;

use egui::Ui;

use super::broadcast::fresh;
use crate::buffer::{BufferKeys, KeyRefusal, Pending, Period, Polled, Relay, Survey};
use crate::connector::Keychain;
use crate::insight::{Archive, Link, Places};
use study::Shown;
use study::imports::Exports;
#[cfg(all(test, unix))]
pub(super) use study::imports::IMPORT as IMPORT_EXPORT;
use study::lab::Lab;

/// Les clés des connecteurs, et les chiffres qu'elles rendent.
#[derive(Debug)]
pub struct Analytics {
    keys: Keychain,
    /// Le trousseau des clés, une fois ouvert ou en train de l'être.
    vault: vault::Kept,
    relay: Relay,
    period: Period,
    /// Ce que les graphiques montrent.
    choice: charts::Choice,
    /// La dernière relève rentrée.
    survey: Option<Survey>,
    /// Les posts connus et leur histoire (SV-435).
    archive: Archive,
    /// Le catalogue et les fichiers de l'analyse (SV-438).
    lab: Lab,
    /// Ce que la vue Analyse garde d'une image à l'autre (SV-437).
    shown: Shown,
    /// Le sélecteur des exports des réseaux et le dernier lu (SV-440).
    exports: Exports,
    pending: Option<Pending<Survey>>,
    /// Vrai si les chiffres ne disent plus les clés : jamais relevés, ou
    /// relevés avant leur dernier changement.
    stale: bool,
    /// La clé en train d'être collée dans Connexions, connecteur par
    /// connecteur.
    drafts: std::collections::BTreeMap<String, String>,
    /// Pourquoi la dernière clé collée n'a pas été gardée, et chez quel
    /// connecteur.
    refusal: Option<(String, KeyRefusal)>,
    /// Vrai si la dernière relève est morte sans rien rendre.
    lost: bool,
    /// Le consentement d'un connecteur en OAuth (SV-497).
    consent: consent::Consent,
    /// Compte les changements de clés : la publication relit les siennes
    /// quand il bouge.
    revision: u64,
}

impl Analytics {
    /// Les chiffres de `keys`, les clés Buffer, dont `relay` fait partir
    /// les relèves ; [`Analytics::unlock`] les prend plutôt au trousseau.
    #[must_use]
    pub fn new(keys: BufferKeys, relay: Relay) -> Self {
        Self {
            keys: Keychain::buffer(keys),
            vault: vault::Kept::default(),
            relay,
            period: Period::default(),
            choice: charts::Choice::default(),
            survey: None,
            archive: Archive::default(),
            lab: Lab::new(Places::default()),
            shown: Shown::default(),
            exports: Exports::default(),
            pending: None,
            stale: true,
            drafts: std::collections::BTreeMap::new(),
            refusal: None,
            lost: false,
            consent: consent::Consent::default(),
            revision: 0,
        }
    }

    /// La page ; une relève part si les chiffres ne disent plus les clés.
    pub(super) fn show(&mut self, ui: &mut Ui) {
        self.collect();
        if self.stale && self.pending.is_none() && !self.keys.is_empty() {
            self.refresh();
        }
        view::show(ui, self);
    }

    /// La vue Analyse (SV-436 à SV-438) ; une relève part comme pour la
    /// Vue d'ensemble.
    pub(super) fn show_study(&mut self, ui: &mut Ui) {
        self.collect();
        if self.stale && self.pending.is_none() && !self.keys.is_empty() {
            self.refresh();
        }
        study::show(ui, self);
    }

    /// Loge les fichiers de l'analyse sous `places`.
    pub(super) fn place(&mut self, places: Places) {
        self.lab = Lab::new(places);
    }

    /// Les constats que le conseil avant publication reprend (SV-439).
    pub(super) fn lessons(&mut self) -> crate::insight::Lessons {
        study::lessons(self)
    }

    /// Les courbes de rétention des posts reliés à leur projet (SV-464).
    pub(super) fn curves(&self) -> crate::insight::Curves {
        let accounts = self.survey.as_ref().map(|s| s.accounts.as_slice());
        let mut curves =
            crate::insight::curves::curves(&self.archive, accounts.unwrap_or_default());
        for overlay in &mut curves.0 {
            overlay.network = super::network::name(&overlay.network).to_owned();
        }
        curves
    }

    /// Les chiffres gardés à la dernière visite (SV-416) : montrés tout
    /// de suite, et relus à la visite seulement s'ils ne sont plus frais.
    pub(super) fn restore(&mut self, survey: Survey) {
        self.stale = !fresh(survey.at, self.relay.now());
        self.survey = Some(survey);
    }

    /// L'histoire des posts gardée à la dernière visite (SV-435).
    pub(super) fn restore_archive(&mut self, archive: Archive) {
        self.archive = archive;
    }

    /// L'histoire des posts.
    pub(super) const fn archive(&self) -> &Archive {
        &self.archive
    }

    /// Relie à leur projet les posts publiés d'ici.
    pub(super) fn link(&mut self, links: Vec<Link>) {
        if !links.is_empty() {
            self.archive.link(links);
        }
    }

    /// Le sélecteur des exports remplacé par `program` (épreuves).
    #[cfg(all(test, unix))]
    pub(super) fn pick_exports_with(&mut self, program: std::path::PathBuf) {
        self.exports = Exports::with(program);
    }

    /// La dernière relève rentrée.
    pub(super) const fn survey(&self) -> Option<&Survey> {
        self.survey.as_ref()
    }

    /// Les clés, et le compte de leurs changements.
    pub(super) const fn keys(&self) -> (&Keychain, u64) {
        (&self.keys, self.revision)
    }

    /// Fait partir une relève.
    fn refresh(&mut self) {
        self.pending = Some(self.relay.start(&self.keys));
        self.stale = false;
        self.lost = false;
    }

    /// La relève partie, si elle est rentrée.
    fn collect(&mut self) {
        let Some(pending) = self.pending.as_mut() else {
            return;
        };
        match pending.poll() {
            Polled::Waiting => return,
            Polled::Done(survey) => {
                self.archive.record(&survey);
                self.survey = Some(survey.over(self.survey.take()));
            }
            Polled::Lost => self.lost = true,
        }
        self.pending = None;
    }
}
