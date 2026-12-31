//! Silences d'un média par un processus `ffmpeg` et son filtre
//! `silencedetect` (docs/INGENIERIE.md § 2.5, premier temps) : les coupes
//! entre phrases se posent dans les silences.
//!
//! `ffmpeg -hide_banner -nostats -v info -i <in> -map 0:a:0
//! -af silencedetect=noise=<db>dB:d=<durée> -f null -`, lancé par
//! `platform::process` : tableau d'arguments, délai, ligne de commande
//! journalisée et rejouable. Le premier flux audio — celui que la timeline
//! lit (`index/reference.rs`), celui de la forme d'onde et de l'extrait
//! audio ; `-vn` laisserait ffmpeg choisir le flux qui a le plus de canaux
//! — est décodé en entier, et rien ne sort sur stdout : le multiplexeur
//! `null` n'écrit pas. Ce qui compte est dans stderr, au niveau `info`,
//! une ligne quand le son passe sous le seuil, une quand il en ressort ;
//! `log.rs` les lit et en fait des [`TimeRange`] exacts.
//!
//! Le seuil ([`SilenceThreshold`]) passe tel quel : le niveau en dBFS,
//! l'échelle de l'option `noise`, et la durée minimale en secondes et
//! microsecondes tronquées, comme tout instant donné à ffmpeg
//! (`ffmpeg_frames/seek.rs`). Le filtre ne mesure que des creux d'au moins
//! cette durée ; les canaux sont mélangés avant la mesure (le défaut
//! `mono=0`), un silence est celui de tous les canaux à la fois.
//!
//! La capture de stderr est bornée à
//! [`svarog_platform::process::DEFAULT_CAPTURE_LIMIT`] : à moins de cent
//! octets la ligne, plus de cinq mille silences avant de perdre le
//! moindre, au-delà de tout film.

use std::ffi::OsString;
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_platform::process::Command;
use svarog_timeline::TimeRange;

use crate::domain::{Error, MediaInfo, SilenceThreshold, Stream};
use crate::ffmpeg_audio::AudioSource;
use crate::ffmpeg_frames::seek;
use crate::index::MediaEntry;
use crate::journal;
use crate::launch;
use crate::port::SilenceDetector;

mod log;

/// Détecte les silences d'un média, un processus `ffmpeg` par média.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegSilenceDetector {
    ffmpeg: PathBuf,
    timeout: Duration,
}

impl FfmpegSilenceDetector {
    /// `binary` : `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le
    /// rend ; `timeout` : au-delà, le processus est tué et la détection
    /// rend [`Error::Timeout`]. Le média est décodé en entier : le délai
    /// se compte en durée de média.
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            ffmpeg: binary,
            timeout,
        }
    }

    /// Les intervalles `[début, fin)` où le premier flux audio de `source`
    /// reste sous le niveau de `threshold` au moins sa durée minimale,
    /// triés, ceux qui se touchent ou se recouvrent réunis. Vide sans
    /// silence. Un silence qui court jusqu'à la fin du flux finit à la
    /// durée sondée du média, jamais après.
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    /// Depuis une tâche tokio, passer par `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si la sonde n'a vu aucun flux audio, sans
    /// processus ; [`Error::NotFound`] si le fichier n'est plus là ;
    /// [`Error::Timeout`] au-delà du délai ; [`Error::Unreadable`] avec les
    /// derniers octets de stderr quand ffmpeg refuse le fichier, la ligne
    /// en cause quand le journal du filtre ne se lit pas, ou l'échec de
    /// lancement quand c'est ffmpeg lui-même qui manque.
    pub fn silences(
        &self,
        source: AudioSource<'_>,
        threshold: SilenceThreshold,
    ) -> Result<Vec<TimeRange>, Error> {
        let span = journal::operation!("silences", source.path);
        journal::timed(&span, || self.detect(source, threshold))
    }

    fn detect(
        &self,
        source: AudioSource<'_>,
        threshold: SilenceThreshold,
    ) -> Result<Vec<TimeRange>, Error> {
        if !has_audio(source.info) {
            return Err(Error::Unsupported {
                path: source.path.to_path_buf(),
                reason: "aucun flux audio".to_owned(),
            });
        }
        launch::check_exists(source.path)?;
        let command = Command::new(
            &self.ffmpeg,
            arguments(source.path, threshold),
            self.timeout,
        );
        let output = launch::block_on(source.path, launch::run(&command, source.path))?;
        log::silences(&output.stderr, source.info.duration).map_err(|line| {
            let detail = format!("journal de silencedetect illisible : « {line} »");
            launch::unreadable(
                source.path,
                io::Error::new(io::ErrorKind::InvalidData, detail),
            )
        })
    }
}

impl SilenceDetector for FfmpegSilenceDetector {
    fn detect_silences(
        &self,
        entry: &MediaEntry,
        threshold: SilenceThreshold,
    ) -> Result<Vec<TimeRange>, Error> {
        self.silences(AudioSource::from(entry), threshold)
    }
}

fn has_audio(info: &MediaInfo) -> bool {
    info.streams
        .iter()
        .any(|stream| matches!(stream, Stream::Audio { .. }))
}

/// `-hide_banner -nostats -v info -i <input> -map 0:a:0 -af
/// silencedetect=noise=<db>dB:d=<durée> -f null -` : le premier flux
/// audio, décodé pour ses seules lignes de journal.
fn arguments(input: &Path, threshold: SilenceThreshold) -> Vec<OsString> {
    let filter = format!(
        "silencedetect=noise={}dB:d={}",
        threshold.db(),
        seek::seconds(threshold.min_duration())
    );
    let mut args: Vec<OsString> = Vec::with_capacity(14);
    args.extend(["-hide_banner", "-nostats", "-v", "info", "-i"].map(OsString::from));
    args.push(input.into());
    args.extend(["-map", "0:a:0", "-af", &filter, "-f", "null", "-"].map(OsString::from));
    args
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
            duration: Timecode::new(90, 1)?,
            streams,
            sequence: None,
        })
    }

    /// La ligne rejouable, telle que le journal l'écrit.
    fn command_line(db: i16, min_duration: (i64, u32)) -> Result<String, Box<dyn StdError>> {
        let threshold = SilenceThreshold::new(db, Timecode::new(min_duration.0, min_duration.1)?)?;
        Ok(Command::new(
            "ffmpeg",
            arguments(Path::new("in.mp4"), threshold),
            Duration::from_secs(1),
        )
        .to_string())
    }

    #[test]
    fn a_media_has_audio_when_any_stream_is_audio() -> TestResult {
        assert!(has_audio(&info(vec![video(), audio()])?));
        assert!(has_audio(&info(vec![audio()])?));
        assert!(!has_audio(&info(vec![video()])?));
        Ok(())
    }

    #[test]
    fn the_command_line_maps_the_first_audio_stream_and_writes_the_threshold_as_ffmpeg_reads_it()
    -> TestResult {
        assert_eq!(
            command_line(-40, (1, 2))?,
            "ffmpeg -hide_banner -nostats -v info -i in.mp4 -map 0:a:0 \
             -af silencedetect=noise=-40dB:d=0.500000 -f null -"
        );
        assert_eq!(
            command_line(0, (2, 1))?,
            "ffmpeg -hide_banner -nostats -v info -i in.mp4 -map 0:a:0 \
             -af silencedetect=noise=0dB:d=2.000000 -f null -"
        );
        // 1/3 s = 333 333,33… µs : tronqué, jamais arrondi.
        assert!(command_line(-60, (1, 3))?.contains("silencedetect=noise=-60dB:d=0.333333 "));
        Ok(())
    }
}
