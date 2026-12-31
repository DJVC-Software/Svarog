//! Ce que le moteur veut d'un fichier : savoir ce qu'il contient — flux,
//! durée, codecs, cadence, résolution, canaux —, voir son image à un
//! instant, et en tirer ce que l'import produit — un proxy, une vignette.
//! Les traits appartiennent à l'appelant (docs/INGENIERIE.md § 2.2) :
//! l'outil qui sonde, qui décode ou qui encode est un adaptateur, et rien
//! de sa forme interne ne remonte ici. Les entités et les erreurs vivent
//! dans `domain.rs`, `frame.rs` et `index.rs` ; ce fichier ne porte que
//! les contrats.
//!
//! `Send + Sync` sur chacun : le service qui les porte (`service.rs`) se
//! garde derrière un verrou depuis les binaires asynchrones, et un port
//! qui ne traverse pas les fils l'en empêcherait.

use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;

use svarog_timeline::{MixLevels, TimeRange, Timecode};

use crate::domain::{
    AudioSpec, Error, ImageSequence, MediaInfo, SilenceThreshold, ThumbnailFormat,
};
use crate::frame::{Frame, FrameSize};
use crate::index::MediaEntry;
use crate::loudness::Loudness;

/// Sonde un fichier média et le décrit tel que le moteur le voit.
pub trait Prober: Send + Sync {
    /// Décrit le média en `path` : conteneur, durée, flux.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] si `path` n'existe pas ; [`Error::Unreadable`] s'il
    /// existe mais ne se lit pas jusqu'au bout ; [`Error::Unsupported`] s'il
    /// se lit mais que le moteur n'en fait rien ; [`Error::Timeout`] si la
    /// sonde dépasse son délai.
    fn probe(&self, path: &Path) -> Result<MediaInfo, Error>;

    /// Décrit la suite d'images de motif `pattern` (`…/%05d.png`), déjà
    /// comptée en `sequence` (SV-433) : la description porte `sequence`,
    /// et sa durée est celle du compte.
    ///
    /// Une sonde qui ne sait lire que des fichiers refuse : c'est le cas
    /// des sondes figées des tests, qui n'ont rien à lire.
    ///
    /// # Errors
    ///
    /// Celles de [`Prober::probe`] ; [`Error::Unsupported`] d'une sonde
    /// qui ne lit pas les suites.
    fn probe_sequence(&self, pattern: &Path, _sequence: ImageSequence) -> Result<MediaInfo, Error> {
        Err(Error::Unsupported {
            path: pattern.to_path_buf(),
            reason: "cette sonde ne lit pas les suites d'images".to_owned(),
        })
    }
}

/// Une sonde partagée sonde comme celle qu'elle porte : la même
/// [`FfprobeProber`](crate::FfprobeProber), en `Arc<dyn Prober>`
/// (docs/INGENIERIE.md § 3.4), sert à la fois le service et la source de
/// trames qui sonde avant chaque extraction.
impl<P: Prober + ?Sized> Prober for Arc<P> {
    fn probe(&self, path: &Path) -> Result<MediaInfo, Error> {
        P::probe(self, path)
    }

    fn probe_sequence(&self, pattern: &Path, sequence: ImageSequence) -> Result<MediaInfo, Error> {
        P::probe_sequence(self, pattern, sequence)
    }
}

/// Rend l'image d'un média à un instant.
///
/// C'est ce que l'aperçu consomme — c'est lui qui permet à l'agent de voir
/// (docs/INGENIERIE.md § 2.6) — et ce que `render` réutilisera pour le
/// compositing. La trame arrive dans un `Arc` et s'y partage, entre
/// l'aperçu, le cache et le rendu, sans jamais être copiée (§ 4.3). Décoder
/// est le travail de l'adaptateur derrière : un processus ffmpeg d'abord,
/// la FFI si un profil l'exige (§ 2.5).
pub trait FrameSource: Send + Sync {
    /// Image du média en `media` à l'instant `t`, à la résolution `size`.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] si `media` n'existe pas ; [`Error::Unreadable`]
    /// s'il existe mais ne se décode pas ; [`Error::Unsupported`] s'il n'a
    /// pas de flux vidéo ou si `t` dépasse sa durée ; [`Error::Timeout`] si
    /// le décodage dépasse son délai.
    fn frame_at(&self, media: &Path, t: Timecode, size: FrameSize) -> Result<Arc<Frame>, Error>;

    /// Image du média indexé `entry` à l'instant `t` : celle de son
    /// fichier, lu comme l'index le décrit. Une suite d'images (SV-433)
    /// ne se lit que par là — sa cadence est dans la description, pas
    /// dans ses fichiers, et une sonde du seul chemin la lirait à 25 i/s.
    /// Par défaut, [`FrameSource::frame_at`] sur son chemin.
    ///
    /// # Errors
    ///
    /// Celles de [`FrameSource::frame_at`].
    fn frame_of(
        &self,
        entry: &MediaEntry,
        t: Timecode,
        size: FrameSize,
    ) -> Result<Arc<Frame>, Error> {
        self.frame_at(&entry.path, t, size)
    }
}

/// Écrit le proxy de travail d'un média là où on le lui demande.
///
/// Le chemin vient du cache ([`crate::DiskCache`]), qui nomme l'entrée
/// par [`ProxyMaker::max_height`] ; c'est l'appelant qui a décidé que
/// cette source méritait un proxy ([`crate::ImportPolicy`]), l'adaptateur
/// ne juge plus.
pub trait ProxyMaker: Send + Sync {
    /// Lignes du proxy produit : ce qui le nomme dans le cache
    /// ([`crate::CacheCategory::Proxy`]).
    fn max_height(&self) -> u32;

    /// Écrit en `output` le proxy de `entry`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux vidéo ;
    /// [`Error::NotFound`] si son fichier n'est plus là ;
    /// [`Error::Unwritable`] si le dossier de `output` ne se crée pas ;
    /// [`Error::Unreadable`] ou [`Error::Timeout`] si l'encodage échoue ou
    /// dépasse son délai ; rien n'est laissé en `output` dans ces cas.
    fn write_proxy(&self, entry: &MediaEntry, output: &Path) -> Result<(), Error>;
}

/// Écrit la vignette d'un média là où on le lui demande.
///
/// Même contrat que [`ProxyMaker`] : le chemin vient du cache, qui nomme
/// l'entrée par [`Thumbnailer::format`].
pub trait Thumbnailer: Send + Sync {
    /// Format des images produites : ce qui les nomme dans le cache
    /// ([`crate::CacheCategory::Thumbnail`]).
    fn format(&self) -> ThumbnailFormat;

    /// Écrit en `output` la vignette de `entry`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux vidéo, ou si
    /// aucune image ne se lit à l'instant de la vignette ;
    /// [`Error::NotFound`] si son fichier n'est plus là ;
    /// [`Error::Unwritable`] si le dossier de `output` ne se crée pas ;
    /// [`Error::Unreadable`] ou [`Error::Timeout`] si l'encodage échoue ou
    /// dépasse son délai ; rien n'est laissé en `output` dans ces cas.
    fn write_thumbnail(&self, entry: &MediaEntry, output: &Path) -> Result<(), Error>;
}

/// Ce qu'une forme d'onde couvre : une plage du média, ou tout le média,
/// en un nombre de seaux.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Sampling {
    /// Plage lue ; `None` pour tout le média.
    pub range: Option<TimeRange>,
    /// Nombre de seaux.
    pub buckets: NonZeroUsize,
}

/// Écrit les pics audio d'un média là où on le lui demande, dans la forme
/// que [`crate::read_peaks`] relit.
///
/// Même contrat que [`Thumbnailer`] : le chemin vient du cache, qui nomme
/// l'entrée par la plage et les seaux ([`crate::CacheCategory::Waveform`]).
pub trait WaveformWriter: Send + Sync {
    /// Écrit en `output` les pics de `entry` sur `sampling`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux audio, ou si la
    /// plage sort de sa durée ; [`Error::NotFound`] si son fichier n'est
    /// plus là ; [`Error::Unreadable`] ou [`Error::Timeout`] si le décodage
    /// échoue ou dépasse son délai ; [`Error::Unwritable`] si `output` ne
    /// s'écrit pas.
    fn write_waveform(
        &self,
        entry: &MediaEntry,
        sampling: Sampling,
        output: &Path,
    ) -> Result<(), Error>;
}

/// Écrit le rythme d'un média là où on le lui demande (SV-432), dans la
/// forme que [`crate::read_beats`] relit.
///
/// Même contrat que [`WaveformWriter`] : le chemin vient du cache
/// ([`crate::CacheCategory::Beats`]).
pub trait BeatWriter: Send + Sync {
    /// Écrit en `output` le rythme de tout `entry`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux audio ;
    /// [`Error::NotFound`] si son fichier n'est plus là ;
    /// [`Error::Unreadable`] ou [`Error::Timeout`] si le décodage échoue ou
    /// dépasse son délai ; [`Error::Unwritable`] si `output` ne s'écrit pas.
    fn write_beats(&self, entry: &MediaEntry, output: &Path) -> Result<(), Error>;
}

/// Mesure la sonie d'un média (SV-414), ce que « Normaliser » lit.
pub trait LoudnessMeter: Send + Sync {
    /// La sonie du premier flux audio de `entry`, sur `range` ou sur tout
    /// le média.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux audio, ou si la
    /// plage sort de sa durée ; [`Error::NotFound`] si son fichier n'est
    /// plus là ; [`Error::Unreadable`] ou [`Error::Timeout`] si la mesure
    /// échoue ou dépasse son délai.
    fn measure_loudness(
        &self,
        entry: &MediaEntry,
        range: Option<TimeRange>,
    ) -> Result<Loudness, Error>;

    /// La sonie intégrée et la crête vraie de chaque tranche de 100 ms
    /// du fichier `input`, un mix rendu hors de l'index (SV-450).
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] si le fichier n'est pas là ;
    /// [`Error::Unreadable`] ou [`Error::Timeout`] si la mesure échoue ou
    /// dépasse son délai.
    fn measure_mix(&self, input: &Path) -> Result<MixLevels, Error>;
}

/// Trouve les silences d'un média (SV-429), là où « Couper les silences »
/// propose ses coupes.
pub trait SilenceDetector: Send + Sync {
    /// Les intervalles `[début, fin)` où le premier flux audio de `entry`
    /// reste sous `threshold`, en temps du média, triés.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux audio ;
    /// [`Error::NotFound`] si son fichier n'est plus là ;
    /// [`Error::Unreadable`] ou [`Error::Timeout`] si la détection échoue
    /// ou dépasse son délai.
    fn detect_silences(
        &self,
        entry: &MediaEntry,
        threshold: SilenceThreshold,
    ) -> Result<Vec<TimeRange>, Error>;
}

/// Écrit la piste audio d'un média dans une forme donnée (SV-451) : ce que
/// la transcription lit, du WAV 16 kHz mono.
///
/// Même contrat que [`WaveformWriter`] : le chemin vient du cache
/// ([`crate::CacheCategory::Audio`]), dont l'extension est celle de la
/// forme.
pub trait AudioWriter: Send + Sync {
    /// Écrit en `output` le premier flux audio de `entry` sous la forme
    /// `spec`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si `entry` n'a pas de flux audio ;
    /// [`Error::NotFound`] si son fichier n'est plus là ;
    /// [`Error::Unreadable`] ou [`Error::Timeout`] si l'extraction échoue
    /// ou dépasse son délai ; [`Error::Unwritable`] si `output` ne s'écrit
    /// pas.
    fn write_audio(&self, entry: &MediaEntry, spec: AudioSpec, output: &Path) -> Result<(), Error>;
}
