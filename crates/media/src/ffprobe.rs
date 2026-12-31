//! Sonde par processus `ffprobe` (docs/INGENIERIE.md § 2.5, premier temps).
//!
//! `ffprobe -v error -print_format json -show_format -show_streams <path>`,
//! lancé par `platform::process` : tableau d'arguments, délai, ligne de
//! commande journalisée et rejouable. Le JSON entre dans des structures
//! privées tolérantes (`output.rs`) puis devient une [`MediaInfo`]
//! (`convert.rs`, un flux à la fois dans `stream.rs`) : la cadence vient de
//! `r_frame_rate`, rationnel, jamais d'`avg_frame_rate` ; la durée vient de
//! la chaîne décimale de `format`, lue chiffre à chiffre, jamais d'un `f64`
//! ([`Timecode::from_decimal`](svarog_timeline::Timecode::from_decimal),
//! ADR 0003).
//!
//! Une suite d'images (SV-433) se sonde de même, sa cadence et son premier
//! numéro devant le motif (`input.rs`) ; sa durée est son compte à sa
//! cadence, exacte, et non la décimale arrondie que ffprobe en écrit.
//!
//! Le port est synchrone et `platform::process` ne l'est pas : le pont est
//! celui de `launch.rs`, partagé avec l'extraction audio.

use std::ffi::{OsStr, OsString};
use std::io;
use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_platform::process::Command;

use crate::domain::{Error, ImageSequence, MediaInfo};
use crate::input;
use crate::journal;
use crate::launch;
use crate::port::Prober;

mod convert;
mod output;
mod stream;

/// Sonde par `ffprobe`, un processus par média.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfprobeProber {
    ffprobe: PathBuf,
    timeout: Duration,
}

impl FfprobeProber {
    /// `binary` : `ffprobe`, tel que [`crate::FfmpegBinaries::ffprobe`] le
    /// rend ; `timeout` : au-delà, le processus est tué et la sonde rend
    /// [`Error::Timeout`].
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            ffprobe: binary,
            timeout,
        }
    }

    /// `before` : ce qui précède le chemin, les options d'une suite.
    async fn run(&self, path: &Path, before: &[OsString]) -> Result<MediaInfo, Error> {
        let fixed = [
            "-v",
            "error",
            "-print_format",
            "json",
            "-show_format",
            "-show_streams",
        ];
        let args = fixed
            .iter()
            .map(OsStr::new)
            .chain(before.iter().map(OsString::as_os_str))
            .chain([path.as_os_str()]);
        let command = Command::new(&self.ffprobe, args, self.timeout);
        let output = launch::run(&command, path).await?;
        let parsed = output::parse(&output.stdout).map_err(|source| {
            let detail = format!("sortie de ffprobe illisible : {source}");
            launch::unreadable(path, io::Error::new(io::ErrorKind::InvalidData, detail))
        })?;
        convert::media_info(path, parsed)
    }
}

impl Prober for FfprobeProber {
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    ///
    /// Depuis une tâche tokio, passer par `spawn_blocking` : un exécuteur
    /// ne se lance pas depuis une tâche d'un autre, tokio le refuse.
    ///
    /// # Errors
    ///
    /// Celles du port. [`Error::Unreadable`] porte les derniers octets de
    /// stderr quand ffprobe refuse le fichier, ou l'échec de lancement
    /// quand c'est ffprobe lui-même qui manque — [`crate::FfmpegBinaries`]
    /// l'a vérifié au démarrage, ce cas est une installation qui a bougé.
    fn probe(&self, path: &Path) -> Result<MediaInfo, Error> {
        let span = journal::operation!("probe", path);
        journal::timed(&span, || {
            launch::check_exists(path)?;
            launch::block_on(path, self.run(path, &[]))
        })
    }

    /// Bloque comme [`FfprobeProber::probe`].
    ///
    /// # Errors
    ///
    /// Celles du port.
    fn probe_sequence(&self, pattern: &Path, sequence: ImageSequence) -> Result<MediaInfo, Error> {
        let span = journal::operation!("probe", pattern);
        journal::timed(&span, || {
            let options = input::sequence_options(sequence);
            let mut info = launch::block_on(pattern, self.run(pattern, &options))?;
            info.duration = sequence.duration().map_err(|_| Error::Unsupported {
                path: pattern.to_path_buf(),
                reason: "durée de la suite hors du temps rationnel".to_owned(),
            })?;
            info.sequence = Some(sequence);
            Ok(info)
        })
    }
}
