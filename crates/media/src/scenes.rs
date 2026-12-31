//! Coupes de scène d'un média par un processus `ffmpeg` et son filtre
//! `scdet` (docs/INGENIERIE.md § 2.5, premier temps) : le plan de scènes
//! de la localisation part des coupes existantes.
//!
//! `ffmpeg -hide_banner -nostats -v verbose -i <in> -map 0:v:0
//! -vf scdet=threshold=<T> -f null -`, lancé par `platform::process` :
//! tableau d'arguments, délai, ligne de commande journalisée et rejouable.
//! Le premier flux vidéo — celui que la timeline lit (`index/reference.rs`)
//! — est décodé en entier, et rien ne sort sur stdout : le multiplexeur
//! `null` n'écrit pas. Ce qui compte est dans stderr, au niveau `verbose`,
//! une ligne par trame dont le score atteint le seuil ; `log.rs` les lit.
//!
//! Le score de `scdet` est sur [0, 100], le seuil du domaine
//! ([`SceneThreshold`]) sur [0, 1] : c'est l'échelle de l'expression
//! `scene` du filtre `select` et de la documentation de ffmpeg, et 0,4 y
//! est la valeur d'usage. La ligne de commande porte donc le seuil
//! multiplié par cent, à deux décimales — celles du score que le filtre
//! imprime. Le repli `select='gt(scene,T)'` n'est pas implémenté : `scdet`
//! figure dans [`crate::REQUIRED_FILTERS`], un ffmpeg qui ne l'a pas est
//! refusé au démarrage par [`crate::FfmpegBinaries`].
//!
//! La capture de stderr est bornée à
//! [`svarog_platform::process::DEFAULT_CAPTURE_LIMIT`] : à moins de cent
//! octets la ligne, plus de dix mille coupes avant de perdre la moindre,
//! au-delà de tout film.

use std::ffi::OsString;
use std::io;
use std::path::PathBuf;
use std::time::Duration;

use svarog_platform::process::Command;
use svarog_timeline::Timecode;

use crate::domain::{Error, MediaInfo, SceneThreshold, Stream};
use crate::index::MediaEntry;
use crate::input;
use crate::journal;
use crate::launch;

mod log;

/// Détecte les coupes de scène d'un média, un processus `ffmpeg` par média.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegSceneDetector {
    ffmpeg: PathBuf,
    timeout: Duration,
}

impl FfmpegSceneDetector {
    /// `binary` : `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le
    /// rend ; `timeout` : au-delà, le processus est tué et la détection
    /// rend [`Error::Timeout`]. Le média est décodé en entier : le délai
    /// se compte en durée de média, pas en trames.
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            ffmpeg: binary,
            timeout,
        }
    }

    /// Les instants où une trame de `entry` diffère de la précédente au
    /// moins autant que `threshold`, dans l'ordre du média. Vide sans
    /// coupe ; la première trame n'en est jamais une.
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    /// Depuis une tâche tokio, passer par `spawn_blocking`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si la sonde n'a vu aucun flux vidéo, sans
    /// processus ; [`Error::NotFound`] si le fichier n'est plus là ;
    /// [`Error::Timeout`] au-delà du délai ; [`Error::Unreadable`] avec les
    /// derniers octets de stderr quand ffmpeg refuse le fichier, la ligne
    /// en cause quand un instant du journal ne se lit pas, ou l'échec de
    /// lancement quand c'est ffmpeg lui-même qui manque.
    pub fn scene_cuts(
        &self,
        entry: &MediaEntry,
        threshold: SceneThreshold,
    ) -> Result<Vec<Timecode>, Error> {
        let path = entry.path.as_path();
        let span = journal::operation!("scene_cuts", path);
        journal::timed(&span, || {
            if !has_video(&entry.info) {
                return Err(Error::Unsupported {
                    path: path.to_path_buf(),
                    reason: "aucun flux vidéo".to_owned(),
                });
            }
            input::check_exists(path, &entry.info)?;
            let args = arguments(input::arguments(path, &entry.info), threshold);
            let command = Command::new(&self.ffmpeg, args, self.timeout);
            let output = launch::block_on(path, launch::run(&command, path))?;
            log::cuts(&output.stderr).map_err(|line| {
                let detail = format!("instant de scdet illisible : « {line} »");
                launch::unreadable(path, io::Error::new(io::ErrorKind::InvalidData, detail))
            })
        })
    }
}

fn has_video(info: &MediaInfo) -> bool {
    info.streams
        .iter()
        .any(|stream| matches!(stream, Stream::Video { .. }))
}

/// `-hide_banner -nostats -v verbose <entrée> -map 0:v:0 -vf
/// scdet=threshold=<T × 100> -f null -` : le premier flux vidéo, décodé
/// pour ses seules lignes de journal.
fn arguments(input: Vec<OsString>, threshold: SceneThreshold) -> Vec<OsString> {
    let filter = format!("scdet=threshold={:.2}", threshold.value() * 100.0);
    let mut args: Vec<OsString> = Vec::with_capacity(18);
    args.extend(["-hide_banner", "-nostats", "-v", "verbose"].map(OsString::from));
    args.extend(input);
    args.extend(["-map", "0:v:0", "-vf", &filter, "-f", "null", "-"].map(OsString::from));
    args
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::FrameRate;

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
    fn command_line(threshold: f64) -> Result<String, Box<dyn StdError>> {
        Ok(Command::new(
            "ffmpeg",
            arguments(
                vec!["-i".into(), "in.mp4".into()],
                SceneThreshold::new(threshold)?,
            ),
            Duration::from_secs(1),
        )
        .to_string())
    }

    #[test]
    fn a_media_has_video_when_any_stream_is_video() -> TestResult {
        assert!(has_video(&info(vec![audio(), video()])?));
        assert!(has_video(&info(vec![video()])?));
        assert!(!has_video(&info(vec![audio()])?));
        Ok(())
    }

    #[test]
    fn the_command_line_maps_the_first_video_stream_and_scales_the_threshold_to_percent()
    -> TestResult {
        assert_eq!(
            command_line(0.4)?,
            "ffmpeg -hide_banner -nostats -v verbose -i in.mp4 -map 0:v:0 \
             -vf scdet=threshold=40.00 -f null -"
        );
        assert_eq!(
            command_line(0.0)?,
            "ffmpeg -hide_banner -nostats -v verbose -i in.mp4 -map 0:v:0 \
             -vf scdet=threshold=0.00 -f null -"
        );
        // 0,29 × 100 n'est pas 29 en flottant ; la ligne, elle, l'est.
        assert!(command_line(0.29)?.contains("scdet=threshold=29.00"));
        Ok(())
    }
}
