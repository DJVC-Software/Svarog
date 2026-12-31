//! Ce que sait la vue Analyse de Diffusion (SV-438) : le catalogue, livré
//! puis complété par les niches de l'utilisateur, relues dès qu'elles
//! changent ; les fichiers de l'étiquetage par l'agent ; et ce que le
//! dernier geste a donné.

use std::collections::HashSet;
use std::time::SystemTime;

use crate::buffer::{Account, paris};
use crate::insight::agent::{self, Item};
use crate::insight::catalog::Catalog;
use crate::insight::engine::Study;
use crate::insight::places::{BATCH, NICHES, REPLY};
use crate::insight::trials::Trials;
use crate::insight::{Archive, Places};
use crate::insight::{forecasts, published};
use crate::tabs::network;

/// Les posts d'un lot, au plus.
const BATCH_MAX: usize = 200;

/// Le catalogue et les fichiers de l'analyse.
#[derive(Debug)]
pub(in crate::tabs::analytics) struct Lab {
    shipped: Catalog,
    pub catalog: Catalog,
    places: Places,
    /// L'heure d'écriture des niches de l'utilisateur relues.
    seen: Option<SystemTime>,
    /// Pourquoi le fichier des niches de l'utilisateur est refusé.
    pub refused: Option<String>,
    /// Ce que le dernier rapport a donné, dit sous son bouton.
    pub reported: Option<(bool, String)>,
    /// Compte les changements du catalogue : l'analyse se refait quand il
    /// bouge.
    pub generation: u64,
    /// Ce que le dernier geste a donné : vrai s'il a réussi.
    pub told: Option<(bool, String)>,
    /// Les essais déclarés (SV-462), relus du cache à l'ouverture.
    pub trials: Trials,
}

impl Lab {
    /// Le catalogue livré, et les fichiers de `places`.
    pub(in crate::tabs::analytics) fn new(places: Places) -> Self {
        // Le catalogue livré est gardé par les épreuves : faux, il
        // laisserait l'analyse sans étiquettes plutôt que la fenêtre
        // sans Diffusion.
        let (shipped, refused) = match Catalog::shipped() {
            Ok(catalog) => (catalog, None),
            Err(error) => (Catalog::default(), Some(error.to_string())),
        };
        Self {
            trials: Trials::read(&places),
            catalog: shipped.clone(),
            shipped,
            places,
            seen: None,
            refused,
            told: None,
            reported: None,
            generation: 0,
        }
    }

    /// Relit les niches de l'utilisateur si leur fichier a changé.
    pub(in crate::tabs::analytics) fn refresh(&mut self) {
        let Some((written, text)) = self.places.user_niches(self.seen) else {
            return;
        };
        self.seen = Some(written);
        match self.shipped.with_user(&text) {
            Ok(catalog) => {
                self.catalog = catalog;
                self.refused = None;
                self.generation += 1;
            }
            Err(error) => self.refused = Some(format!("{NICHES} : {error}")),
        }
    }

    /// Écrit le lot des posts de `archive` qui n'ont d'étiquette ni de la
    /// main ni de l'agent.
    pub(in crate::tabs::analytics) fn write_batch(
        &mut self,
        archive: &Archive,
        accounts: &[Account],
    ) {
        let labels = &archive.labels;
        let items: Vec<Item<'_>> = archive
            .entries
            .iter()
            .filter(|entry| {
                !labels.hand.contains_key(&entry.key) && !labels.agent.contains_key(&entry.key)
            })
            .take(BATCH_MAX)
            .map(|entry| Item {
                key: &entry.key,
                network: accounts
                    .iter()
                    .find(|account| account.id == entry.post.account)
                    .map_or("", |account| account.network.as_str()),
                niche: labels.niches.get(&entry.post.account).map(String::as_str),
                at: entry.post.at,
                text: &entry.post.sheet.text,
                opening: archive
                    .video_of(&entry.key)
                    .map_or("", |video| &video.opening),
            })
            .collect();
        if items.is_empty() {
            self.told = Some((false, "Aucun post à étiqueter.".to_owned()));
            return;
        }
        let reply = self.places.cache.join(REPLY);
        let text = agent::batch(&self.catalog, &items, &reply.display().to_string());
        self.told = Some(match self.places.write(BATCH, &text) {
            Ok(path) => (
                true,
                format!(
                    "{} posts dans {} : donne-le à l'agent, puis relis ses étiquettes.",
                    items.len(),
                    path.display()
                ),
            ),
            Err(error) => (false, format!("Lot non écrit : {error}")),
        });
    }

    /// Relit le fichier d'étiquettes de l'agent dans `archive`.
    pub(in crate::tabs::analytics) fn read_reply(&mut self, archive: &mut Archive) {
        let bytes = match self.places.read(REPLY) {
            Ok(bytes) => bytes,
            Err(error) => {
                self.told = Some((false, format!("{REPLY} non lu : {error}")));
                return;
            }
        };
        let known: HashSet<&str> = archive.entries.iter().map(|e| e.key.as_str()).collect();
        let reply = agent::read(&self.catalog, &bytes, &known);
        let reply = match reply {
            Ok(reply) => reply,
            Err(error) => {
                self.told = Some((false, format!("{REPLY} refusé : {error}")));
                return;
            }
        };
        let kept = reply.tags.len();
        let refused = reply.refused.len();
        archive.label_by_agent(reply.tags);
        let mut said = format!("{kept} posts étiquetés par l'agent.");
        if refused > 0 {
            let first = reply.refused.first().cloned().unwrap_or_default();
            said = format!("{said} {refused} refus, dont : {first}");
        }
        self.told = Some((refused == 0, said));
    }

    /// Écrit le rapport `text` sous le nom `name` dans le cache, et dit
    /// où.
    pub(in crate::tabs::analytics) fn report(&mut self, name: &str, text: &str) {
        self.reported = Some(match self.places.write(name, text) {
            Ok(path) => (
                true,
                format!(
                    "Rapport écrit dans {} : donne-le à l'agent.",
                    path.display()
                ),
            ),
            Err(error) => (false, format!("Rapport non écrit : {error}")),
        });
    }

    /// Garde les essais dans le cache ; un échec se dit sous la carte.
    pub(in crate::tabs::analytics) fn keep_trials(&mut self) {
        if self.places.cache.as_os_str().is_empty() {
            return;
        }
        if let Err(error) = self.trials.write(&self.places) {
            self.told = Some((false, format!("Essais non gardés : {error}")));
        }
    }

    /// Écrit dans le cache de quoi prévoir un brouillon (SV-463), que le
    /// serveur lit au contrôle avant publication. Sans dossier de
    /// l'analyse, rien ; un échec se tait : le contrôle dira « pas
    /// d'analyse » plutôt qu'une prévision d'avant.
    pub(in crate::tabs::analytics) fn foresee(&self, study: &Study) {
        if self.places.cache.as_os_str().is_empty() {
            return;
        }
        let text = forecasts::text(&study.model.benches, &study.samples, &self.catalog);
        if self.places.write(forecasts::FILE, &text).is_err() {
            let _gone = std::fs::remove_file(self.places.cache.join(forecasts::FILE));
        }
    }

    /// Écrit dans le cache les posts publiés depuis Svarog que `archive`
    /// relie à leur projet (SV-439), nommés par les posts de `study` :
    /// le contrôle avant publication y juge l'originalité. Un échec
    /// efface le fichier : le contrôle dira « non vérifié » plutôt que de
    /// juger sur une liste d'avant.
    pub(in crate::tabs::analytics) fn list_published(&self, archive: &Archive, study: &Study) {
        if self.places.cache.as_os_str().is_empty() {
            return;
        }
        let seen = |key: &str| {
            let sample = study.samples.iter().find(|sample| sample.key == key)?;
            let day = paris::to_paris(sample.at);
            let network = network::name(&sample.network).to_owned();
            Some((
                network,
                format!("{:02}/{:02}/{}", day.day, day.month, day.year),
            ))
        };
        let text = published::text(&archive.links, seen);
        if self.places.write(published::FILE, &text).is_err() {
            let _gone = std::fs::remove_file(self.places.cache.join(published::FILE));
        }
    }
}
