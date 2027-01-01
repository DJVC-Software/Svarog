//! Le cas d'usage d'import (docs/INGENIERIE.md § 2.1 : le service
//! orchestre, les ports font) : sonder, identifier, indexer, puis produire
//! le proxy et la vignette sous le cache. Et ce qui suit l'import — lire
//! (`lookup.rs`), relier et retirer (`change.rs`).
//!
//! Tout arrive par construction ([`ServiceDeps`]) : les ports
//! ([`Prober`], [`FrameSource`], [`ProxyMaker`], [`Thumbnailer`]), le
//! cache, l'index d'un projet et la politique d'import
//! ([`ImportPolicy`], `policy.rs`). Le service ne connaît aucun
//! adaptateur ; ce qu'il produit passe par
//! [`DiskCache::get_or_create`] — `cache.get_or_create(key, |path|
//! port.write(entry, path))` —, le cache nomme l'entrée par l'empreinte et
//! les paramètres du port, et un fichier déjà là n'est pas refait.
//!
//! Importer deux fois le même contenu — le même fichier, ou une copie
//! ailleurs — rend le même identifiant, sans en consommer : c'est
//! l'empreinte qui identifie ([`MediaIndex::import`]), et le proxy comme
//! la vignette sont rendus par le cache sans processus. Le rapport
//! ([`ImportReport`]) est le même, `proxy_scheduled` compris.
//!
//! Le générateur d'identifiants n'est pas porté ici : il arrive à chaque
//! [`MediaService::import`], comme à [`MediaIndex::import`]. La timeline
//! vérifie chaque identifiant de média qu'elle porte contre son propre
//! générateur (`timeline/validate/carried.rs`, `IdAboveGenerator`) : un
//! générateur du service donnerait des identifiants qu'elle ne
//! reconnaîtrait pas. Celui du projet vit donc dans sa timeline, qui le
//! prête par `Timeline::ids_mut` (SV-119) ; le recevoir par appel est ce
//! qui rend ce prêt possible.
//!
//! L'index, lui, est porté ici, mais il appartient au projet ouvert :
//! [`MediaService::set_index`] l'installe à l'ouverture et le remet à vide
//! à la fermeture, [`MediaService::index`] le rend à qui l'écrit.
//!
//! Le proxy est produit ici, en bloquant, le temps de l'encodage :
//! `proxy_scheduled` dit que la politique en a demandé un, et il est là
//! quand l'import rend. La file de fond et sa progression viennent avec
//! le service de rendu (SV-078). `&mut self` partout : le cache ne se
//! partage pas entre fils ([`DiskCache`]), le service se garde derrière
//! un verrou, et ses ports sont `Send + Sync` pour cela.
//!
//! Tout ce qui fait échouer un import remonte dans [`Error::Import`],
//! avec le chemin demandé : une erreur du cache nomme le fichier qu'il
//! écrivait, celle-là dit quel média on importait. L'entrée, une fois dans
//! l'index, y reste même si le proxy échoue : la sonde a réussi, et
//! réimporter reprend le proxy sans consommer d'identifiant.
//!
//! Chaque opération du service tourne dans un span `tracing` (`journal.rs`)
//! qui porte le chemin, l'identifiant du média — enregistré après coup à
//! l'import, dès qu'on le sait — et sa durée ; les spans des ports et les
//! lignes de leurs processus s'y emboîtent.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use svarog_timeline::{IdGen, MediaId};

use crate::cache::{CacheCategory, CacheKey, DiskCache};
use crate::domain::{Error, MediaInfo};
use crate::index::{MediaEntry, MediaIndex};
use crate::journal;
use crate::port::{
    AudioWriter, BeatWriter, FrameSource, LoudnessMeter, Prober, ProxyMaker, SilenceDetector,
    Thumbnailer, WaveformWriter,
};

pub use self::lookup::Thumbnail;
pub use self::policy::{ImportPolicy, ProxyRule};

mod audio;
mod beats;
mod change;
mod generated;
mod lookup;
mod loudness;
mod nested;
mod policy;
mod sequence;
mod silences;

/// Le cas d'usage d'import et ce qui le suit, sur l'index d'un projet.
pub struct MediaService {
    prober: Arc<dyn Prober>,
    frames: Arc<dyn FrameSource>,
    proxies: Arc<dyn ProxyMaker>,
    thumbnails: Arc<dyn Thumbnailer>,
    waveforms: Arc<dyn WaveformWriter>,
    loudness: Arc<dyn LoudnessMeter>,
    beats: Arc<dyn BeatWriter>,
    silences: Arc<dyn SilenceDetector>,
    audio: Arc<dyn AudioWriter>,
    cache: DiskCache,
    index: MediaIndex,
    policy: ImportPolicy,
}

/// Ce que le service reçoit à la construction.
///
/// Une structure plutôt que huit paramètres (docs/INGENIERIE.md § 3.2) ;
/// `Arc<dyn …>` pour l'injection, comme `render` et `speech` (§ 3.4) :
/// c'est l'adaptateur derrière chaque port qui décide — processus ou
/// FFI — sans que le service change, et le même adaptateur se partage
/// avec qui d'autre en a besoin — la sonde, entre le service et la source
/// de trames, qui sonde avant chaque extraction.
pub struct ServiceDeps {
    /// Sonde chaque média à l'import et au relien.
    pub prober: Arc<dyn Prober>,
    /// Rend l'image d'un média — depuis son proxy quand il en a un.
    pub frames: Arc<dyn FrameSource>,
    /// Écrit les proxys que la politique demande.
    pub proxies: Arc<dyn ProxyMaker>,
    /// Écrit les vignettes que la politique demande.
    pub thumbnails: Arc<dyn Thumbnailer>,
    /// Écrit les pics audio qu'on demande d'un média (SV-395).
    pub waveforms: Arc<dyn WaveformWriter>,
    /// Mesure la sonie qu'on demande d'un média (SV-414).
    pub loudness: Arc<dyn LoudnessMeter>,
    /// Écrit le rythme qu'on demande d'un média (SV-432).
    pub beats: Arc<dyn BeatWriter>,
    /// Trouve les silences qu'on demande d'un média (SV-429).
    pub silences: Arc<dyn SilenceDetector>,
    /// Écrit la piste audio qu'on demande d'un média (SV-451).
    pub audio: Arc<dyn AudioWriter>,
    /// Où proxys et vignettes vont, sous un plafond.
    pub cache: DiskCache,
    /// Les médias du projet ; vide pour un projet neuf, relu par
    /// `project` sinon.
    pub index: MediaIndex,
    /// Ce que l'import produit en plus de sonder et d'indexer.
    pub policy: ImportPolicy,
}

/// Ce qu'un import a fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ImportReport {
    /// Identifiant du média, nouveau ou déjà connu pour ce contenu.
    pub id: MediaId,
    /// Ce que la sonde en a dit — à son premier import, pour un contenu
    /// déjà connu.
    pub info: MediaInfo,
    /// La politique a demandé un proxy pour cette source, et il est
    /// enregistré dans l'entrée ([`MediaEntry::proxy`]).
    pub proxy_scheduled: bool,
}

impl MediaService {
    /// Le service sur `deps`, sans rien lancer.
    #[must_use]
    pub fn new(deps: ServiceDeps) -> Self {
        Self {
            prober: deps.prober,
            frames: deps.frames,
            proxies: deps.proxies,
            thumbnails: deps.thumbnails,
            waveforms: deps.waveforms,
            loudness: deps.loudness,
            beats: deps.beats,
            silences: deps.silences,
            audio: deps.audio,
            cache: deps.cache,
            index: deps.index,
            policy: deps.policy,
        }
    }

    /// L'index des médias du projet servi, tel qu'un fichier le porte :
    /// c'est lui que `project` écrit à chaque sauvegarde.
    #[must_use]
    pub const fn index(&self) -> &MediaIndex {
        &self.index
    }

    /// Donne au service l'index du projet qu'on vient d'ouvrir, à la place
    /// de celui qu'il servait.
    ///
    /// Un service vit plus longtemps qu'un projet : ses ports, son cache
    /// et sa politique ne changent pas d'une ouverture à l'autre, seul
    /// l'index change. Celui de [`ServiceDeps`] est l'état de départ ;
    /// celui-ci est ce qu'une ouverture installe et ce qu'une fermeture
    /// remet à vide. Rien n'est revérifié : l'index arrive de `project`,
    /// qui vient de résoudre ses chemins et de chercher ce qui manquait.
    pub fn set_index(&mut self, index: MediaIndex) {
        self.index = index;
    }

    /// Importe le fichier en `path` : sonde, empreinte, entrée dans
    /// l'index sous un identifiant de `ids` — ou sous celui d'un contenu
    /// déjà connu —, puis le proxy et la vignette que la politique
    /// demande, produits par le cache ou rendus par lui s'ils y sont.
    ///
    /// Bloque le fil appelant le temps de la sonde et des encodages.
    ///
    /// # Errors
    ///
    /// [`Error::Import`] sur tout échec, avec `path` et la cause : celles
    /// de la sonde et de l'empreinte, [`Error::IdsExhausted`], puis celles
    /// des ports et du cache.
    pub fn import(&mut self, ids: &mut IdGen, path: &Path) -> Result<ImportReport, Error> {
        let span = journal::operation!("import", path, media_id = tracing::field::Empty);
        journal::timed(&span, || self.import_at(ids, path)).map_err(|source| Error::Import {
            path: path.to_path_buf(),
            source: Box::new(source),
        })
    }

    fn import_at(&mut self, ids: &mut IdGen, path: &Path) -> Result<ImportReport, Error> {
        let id = self.index.import(self.prober.as_ref(), ids, path)?;
        self.complete(id)
    }

    /// Ce qui suit l'entrée de `id` dans l'index, fichier ou suite
    /// d'images : le proxy et la vignette que la politique demande.
    fn complete(&mut self, id: MediaId) -> Result<ImportReport, Error> {
        // Le span d'`import` est le courant : l'identifiant n'existe qu'à
        // partir d'ici, les lignes qui suivent le portent.
        tracing::Span::current().record("media_id", tracing::field::debug(id));
        let entry = self.info(id)?.clone();
        let proxy_scheduled = self.policy.wants_proxy(&entry.info);
        if proxy_scheduled {
            let proxy = self.produce_proxy(&entry)?;
            self.index.set_proxy(id, proxy)?;
        }
        if self.policy.thumbnails {
            self.produce_thumbnail(&entry)?;
        }
        tracing::info!(
            proxy_scheduled,
            thumbnail = self.policy.thumbnails,
            "média importé"
        );
        Ok(ImportReport {
            id,
            info: entry.info,
            proxy_scheduled,
        })
    }

    /// Le proxy de `entry` par le cache : rendu s'il y est, marqué comme
    /// le plus récent, écrit par le port sinon — à l'import, et à chaque
    /// image lue dessus (`lookup.rs`).
    fn produce_proxy(&mut self, entry: &MediaEntry) -> Result<PathBuf, Error> {
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Proxy {
                max_height: self.proxies.max_height(),
            },
        };
        self.cache
            .get_or_create(key, |path| self.proxies.write_proxy(entry, path))
    }

    /// La vignette de `entry` par le cache : rendue si elle y est, écrite
    /// par le port sinon. Un média sans image n'en a pas, et ce n'est pas
    /// un échec de l'import : la liste montrera son nom.
    fn produce_thumbnail(&mut self, entry: &MediaEntry) -> Result<(), Error> {
        if entry.info.video_height().is_none() {
            tracing::debug!(media = %entry.path.display(), "aucun flux vidéo, pas de vignette");
            return Ok(());
        }
        self.thumbnail_at(entry).map(|_thumbnail| ())
    }
}

#[cfg(test)]
mod tests {
    use super::MediaService;

    // Le service se garde derrière un verrou depuis les binaires
    // asynchrones : c'est à la compilation que ce test juge, un port sans
    // `Send + Sync` le ferait échouer avant de tourner.
    #[test]
    fn the_service_crosses_threads() {
        fn assert_send_sync<T: Send + Sync>() {}
        assert_send_sync::<MediaService>();
    }
}
