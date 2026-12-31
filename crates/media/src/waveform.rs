//! Pics audio d'un média par un processus `ffmpeg` (docs/INGENIERIE.md
//! § 2.5, premier temps) : la forme d'onde qui laisse l'agent repérer
//! silences et attaques sans écouter.
//!
//! `ffmpeg -v error [-ss <début>] -t <durée> -i <in> -map 0:a:0 -ac 1
//! -ar 48000 -f f32le pipe:1` (`command.rs`), la durée étant celle de la
//! plage ou, sans plage, celle du média sondé, lancé par
//! `platform::process` : tableau d'arguments, délai, ligne de commande
//! journalisée et rejouable. Les échantillons arrivent sur stdout en
//! flottants 32 bits, mono, à 48 kHz, et un réducteur en Rust
//! (`reduce.rs`) les répartit en seaux : minimum, maximum et valeur
//! efficace par seau. Pas de filtre `showwavespic` : il rend une image,
//! le moteur veut des nombres.
//!
//! La capture de stdout est bornée à ce que la durée annonce (`span.rs`).
//! Le prix de cette capture entière : une heure de média fait 691 Mio de
//! stdout avant réduction ; une plage le borne, et un réducteur au fil de
//! l'eau sera le pas suivant si un profil le montre.
//!
//! [`FfmpegWaveformExtractor::waveform`] rend les pics en mémoire ;
//! [`write_peaks`] les écrit au chemin qu'on lui donne, dans la forme de
//! `peaks.rs` (du JSON versionné, que [`read_peaks`] relit). C'est ce qui
//! se compose avec [`crate::DiskCache::get_or_create`] sous la clé
//! [`crate::CacheCategory::Waveform`] (empreinte, plage, seaux) — c'est
//! pour elle que l'[`AudioSource`] porte l'empreinte :
//! `cache.get_or_create(key, |path| write_peaks(path,
//! &extractor.waveform(source, range, buckets)?))`.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::{Deserialize, Serialize};
use svarog_platform::process::Command;
use svarog_timeline::TimeRange;

use crate::domain::{Error, MediaInfo, Stream};
use crate::ffmpeg_audio::AudioSource;
use crate::index::MediaEntry;
use crate::journal;
use crate::launch;
use crate::port::{Sampling, WaveformWriter};

pub use self::peaks::{read_peaks, write_peaks};

use self::command::arguments;
use self::reduce::reduce;

mod command;
mod peaks;
mod reduce;
mod span;

/// Minimum, maximum et valeur efficace des échantillons d'un seau.
///
/// Des `f32`, pas des rationnels : ce sont des amplitudes, dans l'échelle
/// où ffmpeg décode (`f32le`, pleine échelle à ±1,0), pas du temps — la
/// règle de docs/INGENIERIE.md § 2.3 ne porte que sur le temps. Un média
/// saturé peut dépasser ±1,0. Sérialisé par `derive` dans le fichier
/// `.peaks` du cache (`peaks.rs`).
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Peak {
    /// Échantillon le plus bas du seau.
    pub min: f32,
    /// Échantillon le plus haut du seau.
    pub max: f32,
    /// Racine de la moyenne des carrés : l'énergie du seau, ce qui
    /// distingue un silence d'une attaque quand les crêtes se ressemblent.
    pub rms: f32,
}

/// Pics audio par `ffmpeg`, un processus par forme d'onde.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegWaveformExtractor {
    ffmpeg: PathBuf,
    timeout: Duration,
}

impl FfmpegWaveformExtractor {
    /// `binary` : `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le
    /// rend ; `timeout` : au-delà, le processus est tué et l'extraction
    /// rend [`Error::Timeout`].
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            ffmpeg: binary,
            timeout,
        }
    }

    /// Les pics du premier flux audio de `source`, sur `range` ou sur tout
    /// le média, en `buckets` seaux de même taille à un échantillon près —
    /// jamais plus de seaux qu'il n'y a d'échantillons.
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    /// Depuis une tâche tokio, passer par `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si la sonde n'a vu aucun flux audio, si
    /// `range` sort de la durée sondée, ou si ffmpeg ne rend aucun
    /// échantillon sur la plage ; [`Error::NotFound`] si le fichier n'est
    /// plus là ; [`Error::Timeout`] au-delà du délai ;
    /// [`Error::Unreadable`] avec les derniers octets de stderr quand
    /// ffmpeg refuse le fichier, ou l'échec de lancement quand c'est
    /// ffmpeg lui-même qui manque.
    pub fn waveform(
        &self,
        source: AudioSource<'_>,
        range: Option<TimeRange>,
        buckets: NonZeroUsize,
    ) -> Result<Vec<Peak>, Error> {
        let operation = journal::operation!("waveform", source.path, buckets = %buckets);
        journal::timed(&operation, || self.extract(source, range, buckets))
    }

    fn extract(
        &self,
        source: AudioSource<'_>,
        range: Option<TimeRange>,
        buckets: NonZeroUsize,
    ) -> Result<Vec<Peak>, Error> {
        Ok(reduce(self.decode(source, range)?.into_iter(), buckets))
    }

    /// Les échantillons du premier flux audio de `source`, mono à 48 kHz,
    /// sur `range` ou tout le média : ce que la forme d'onde réduit, et ce
    /// que l'analyse du rythme lit (`beats.rs`). Mêmes refus que
    /// [`Self::waveform`].
    pub(crate) fn decode(
        &self,
        source: AudioSource<'_>,
        range: Option<TimeRange>,
    ) -> Result<Vec<f32>, Error> {
        if !has_audio(source.info) {
            return Err(Error::Unsupported {
                path: source.path.to_path_buf(),
                reason: "aucun flux audio".to_owned(),
            });
        }
        let duration = span::span(source.path, source.info.duration, range)?;
        launch::check_exists(source.path)?;
        let args = arguments(source.path, range.map(|range| range.start()), duration);
        let mut command = Command::new(&self.ffmpeg, args, self.timeout);
        command.capture_limit = span::capture_limit(duration);
        let output = launch::block_on(source.path, launch::run(&command, source.path))?;
        // Une plage dans la durée du conteneur mais après la fin du flux
        // audio — une vidéo plus longue que son son : ffmpeg n'a rien à
        // rendre et le dit par une sortie vide, pas par un code d'erreur.
        if output.stdout.is_empty() {
            return Err(Error::Unsupported {
                path: source.path.to_path_buf(),
                reason: "aucun échantillon audio".to_owned(),
            });
        }
        Ok(samples(&output.stdout).collect())
    }
}

impl WaveformWriter for FfmpegWaveformExtractor {
    fn write_waveform(
        &self,
        entry: &MediaEntry,
        sampling: Sampling,
        output: &Path,
    ) -> Result<(), Error> {
        let peaks = self.waveform(AudioSource::from(entry), sampling.range, sampling.buckets)?;
        write_peaks(output, &peaks)
    }
}

fn has_audio(info: &MediaInfo) -> bool {
    info.streams
        .iter()
        .any(|stream| matches!(stream, Stream::Audio { .. }))
}

/// Les flottants petit-boutistes de stdout ; un reste de moins de quatre
/// octets — une capture coupée — est ignoré.
fn samples(stdout: &[u8]) -> impl ExactSizeIterator<Item = f32> {
    let (whole, _short_tail) = stdout.as_chunks::<4>();
    whole.iter().map(|bytes| f32::from_le_bytes(*bytes))
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn video() -> Stream {
        Stream::Video {
            codec: "h264".to_owned(),
            width: 1280,
            height: 720,
            frame_rate: FrameRate::FPS_25,
            pixel_format: "yuv420p".to_owned(),
            color: None,
        }
    }

    fn audio() -> Stream {
        Stream::Audio {
            codec: "aac".to_owned(),
            sample_rate: 48_000,
            channels: 2,
            layout: Some("stereo".to_owned()),
            language: None,
        }
    }

    fn info(streams: Vec<Stream>) -> Result<MediaInfo, Box<dyn StdError>> {
        Ok(MediaInfo {
            container: "mov,mp4".to_owned(),
            duration: Timecode::new(10, 1)?,
            streams,
            sequence: None,
        })
    }

    #[test]
    fn a_media_has_audio_when_any_stream_is_audio() -> TestResult {
        assert!(has_audio(&info(vec![video(), audio()])?));
        assert!(!has_audio(&info(vec![video()])?));
        Ok(())
    }

    #[test]
    fn stdout_is_read_as_little_endian_floats_and_a_short_tail_is_dropped() {
        let mut bytes = Vec::new();
        bytes.extend_from_slice(&0.5_f32.to_le_bytes());
        bytes.extend_from_slice(&(-0.25_f32).to_le_bytes());
        bytes.extend_from_slice(&[0, 0, 128]);
        let read: Vec<f32> = samples(&bytes).collect();
        assert_eq!(read.len(), 2);
        assert!((read[0] - 0.5).abs() < f32::EPSILON);
        assert!((read[1] + 0.25).abs() < f32::EPSILON);
    }
}
