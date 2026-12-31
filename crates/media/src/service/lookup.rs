//! Ce qui se lit par le service sans rien changer à l'index : une entrée,
//! toutes les entrées, l'image d'un média à un instant, sa vignette et sa
//! forme d'onde (SV-395).
//!
//! La vignette se demande au cache comme le proxy, et pour la même raison :
//! [`MediaService::import`](super::MediaService::import) l'a produite si la
//! politique la demandait, mais le cache a pu l'évincer depuis, et c'est
//! lui qui sait. Un média sans image n'en a pas, et ce n'est pas un refus —
//! `None` le dit.
//!
//! L'image se lit sur le proxy quand l'entrée en a un et que la classe
//! demandée n'est pas la source (docs/INGENIERIE.md § 4.3 : aperçu et
//! transcription travaillent sur le proxy, seul le rendu final touche la
//! source). Un proxy de 540 lignes suffit à une trame `Proxy` comme à une
//! `Thumbnail` ; une trame `Native` est la source, par définition.
//!
//! Le proxy se demande au cache à chaque image, pas au chemin que
//! l'entrée garde : [`MediaEntry::proxy`] dit que la politique en a
//! demandé un, le cache dit s'il est encore là. Il peut l'avoir évincé
//! sous son plafond — l'entrée, elle, garde le chemin — et il le refait
//! alors, le temps d'un encodage, plutôt que de lire la source : c'est
//! le levier de § 4.3, l'image suivante le trouve, et la file de fond qui
//! l'éviterait vient avec SV-294. Passer par le cache marque aussi le
//! proxy comme le plus récemment demandé : lu directement, le proxy du
//! média qu'on regarde toute la journée serait le premier évincé.

use std::path::PathBuf;
use std::sync::Arc;

use svarog_timeline::{MediaId, Timecode};

use crate::cache::{CacheCategory, CacheKey};
use crate::domain::{Error, ThumbnailFormat};
use crate::frame::{Frame, FrameSize};
use crate::index::MediaEntry;
use crate::journal;
use crate::port::Sampling;
use crate::waveform::{Peak, read_peaks};

use super::MediaService;

/// La vignette d'un média, là où le cache la tient.
///
/// Le format vient du port qui l'a écrite ([`crate::Thumbnailer::format`])
/// et non de l'extension du fichier : qui la sert — un bloc image du
/// protocole MCP (SV-142) — doit en nommer le type sans le deviner.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Thumbnail {
    /// Où elle est, sous la racine du cache.
    pub path: PathBuf,
    /// Ce qu'elle est.
    pub format: ThumbnailFormat,
}

impl MediaService {
    /// Tout ce que l'index sait du média `id` : chemin, empreinte,
    /// description sondée, proxy, date d'import.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id`.
    pub fn info(&self, id: MediaId) -> Result<&MediaEntry, Error> {
        self.index.entry(id).ok_or(Error::UnknownMedia { id })
    }

    /// Tous les médias du projet, par identifiant croissant.
    #[must_use]
    pub fn list(&self) -> impl ExactSizeIterator<Item = (MediaId, &MediaEntry)> {
        self.index.iter()
    }

    /// L'image du média `id` à l'instant `t`, dans la classe `size` —
    /// lue sur son proxy quand il en a un et que `size` n'est pas
    /// [`FrameSize::Native`]. Le proxy vient du cache, qui le refait s'il
    /// l'a évincé.
    ///
    /// Bloque le fil appelant le temps du décodage — et de l'encodage,
    /// quand le cache doit refaire le proxy.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// [`crate::ProxyMaker::write_proxy`] et du cache si un proxy évincé ne
    /// se refait pas ; celles de [`crate::FrameSource::frame_at`] sinon,
    /// qui nomment le fichier lu — le proxy, ou la source.
    pub fn frame_at(
        &mut self,
        id: MediaId,
        t: Timecode,
        size: FrameSize,
    ) -> Result<Arc<Frame>, Error> {
        let entry = self.info(id)?;
        let span =
            journal::operation!("frame_at", entry.path, media_id = ?id, t = %t, size = ?size);
        if size == FrameSize::Native || entry.proxy.is_none() {
            return journal::timed(&span, || self.frames.frame_of(entry, t, size));
        }
        let entry = entry.clone();
        journal::timed(&span, || {
            let proxy = self.produce_proxy(&entry)?;
            self.frames.frame_at(&proxy, t, size)
        })
    }

    /// La vignette du média `id`, par le cache — écrite par le port si
    /// elle n'y est plus ; `None` quand le média n'a pas d'image, ce qui
    /// n'est pas un refus.
    ///
    /// Bloque le fil appelant le temps de l'encodage quand le cache doit
    /// la refaire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// [`crate::Thumbnailer::write_thumbnail`] et du cache si elle ne se
    /// refait pas.
    pub fn thumbnail(&mut self, id: MediaId) -> Result<Option<Thumbnail>, Error> {
        let entry = self.info(id)?.clone();
        if entry.info.video_height().is_none() {
            return Ok(None);
        }
        let span = journal::operation!("thumbnail", entry.path, media_id = ?id);
        let format = self.thumbnails.format();
        let path = journal::timed(&span, || self.thumbnail_at(&entry))?;
        Ok(Some(Thumbnail { path, format }))
    }

    /// La vignette de `entry` par le cache : rendue si elle y est, écrite
    /// par le port sinon. L'appelant a déjà vu que `entry` a une image.
    pub(super) fn thumbnail_at(&mut self, entry: &MediaEntry) -> Result<PathBuf, Error> {
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Thumbnail {
                format: self.thumbnails.format(),
            },
        };
        self.cache
            .get_or_create(key, |path| self.thumbnails.write_thumbnail(entry, path))
    }

    /// Les pics audio du média `id` sur `sampling`, par le cache — écrits
    /// par le port s'ils n'y sont pas.
    ///
    /// Bloque le fil appelant le temps du décodage quand le cache doit les
    /// écrire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si l'index ne connaît pas `id` ; celles de
    /// [`crate::WaveformWriter::write_waveform`] et du cache s'ils ne
    /// s'écrivent pas ; celles de [`read_peaks`] si le fichier du cache ne
    /// se relit pas.
    pub fn waveform(&mut self, id: MediaId, sampling: Sampling) -> Result<Vec<Peak>, Error> {
        let entry = self.info(id)?.clone();
        let span = journal::operation!("waveform", entry.path, media_id = ?id);
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Waveform {
                range: sampling.range,
                buckets: sampling.buckets,
            },
        };
        let path = journal::timed(&span, || {
            self.cache.get_or_create(key, |path| {
                self.waveforms.write_waveform(&entry, sampling, path)
            })
        })?;
        read_peaks(&path)
    }
}
