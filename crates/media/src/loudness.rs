//! La sonie d'un média par un processus `ffmpeg` et son filtre `ebur128`
//! (SV-414) : ce que « Normaliser » lit pour amener un clip à −14 LUFS,
//! la cible des réseaux, ou à −16 et −23.
//!
//! `ffmpeg -hide_banner -nostats -v info [-ss <début>] -t <durée> -i <in>
//! -map 0:a:0 -af ebur128=framelog=quiet:peak=sample -f null -`. Le premier
//! flux audio — celui que la timeline lit — est décodé sur la plage
//! demandée ; rien ne sort sur stdout. `ebur128` écrit son résumé dans
//! stderr à la fin, au niveau `info` : la sonie intégrée (EBU R128, en
//! LUFS) et la crête d'échantillon (en dBFS). `summary.rs` les lit.
//!
//! **Des dixièmes entiers**, comme ffmpeg les écrit (`-21.8 LUFS`) : la
//! valeur se compare et se relit à l'identique, et le gain qu'on en tire
//! est un entier de décibels au dixième près, bien en deçà de ce qu'une
//! oreille distingue.
//!
//! Pas de cache : une mesure se demande d'un clic, et un clip de quelques
//! minutes se décode en une ou deux secondes.

use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use svarog_platform::process::Command;
use svarog_timeline::{MixLevels, TimeRange, Timecode};

use crate::domain::{Error, Stream};
use crate::ffmpeg_audio::AudioSource;
use crate::index::MediaEntry;
use crate::journal;
use crate::launch;
use crate::port::LoudnessMeter;

mod mix;
mod summary;

/// La sonie d'un son, en dixièmes.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub struct Loudness {
    /// La sonie intégrée, en dixièmes de LUFS : `-218` pour −21,8 LUFS.
    /// Un silence se lit −70 LUFS, le plancher d'`ebur128`.
    pub integrated: i32,
    /// La crête d'échantillon, en dixièmes de dBFS ; `None` pour un
    /// silence, dont la crête est −∞.
    pub peak: Option<i32>,
}

/// Mesure la sonie d'un média, un processus `ffmpeg` par mesure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegLoudnessMeter {
    ffmpeg: PathBuf,
    timeout: Duration,
}

impl FfmpegLoudnessMeter {
    /// `binary` : `ffmpeg`, tel que [`crate::FfmpegBinaries::ffmpeg`] le
    /// rend ; `timeout` : au-delà, le processus est tué et la mesure rend
    /// [`Error::Timeout`].
    #[must_use]
    pub fn new(binary: PathBuf, timeout: Duration) -> Self {
        Self {
            ffmpeg: binary,
            timeout,
        }
    }

    /// La sonie du premier flux audio de `source`, sur `range` ou sur tout
    /// le média.
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] si la sonde n'a vu aucun flux audio ou si
    /// `range` sort de la durée sondée ; [`Error::NotFound`] si le fichier
    /// n'est plus là ; [`Error::Timeout`] au-delà du délai ;
    /// [`Error::Unreadable`] quand ffmpeg refuse le fichier ou que son
    /// résumé ne se lit pas.
    pub fn measure(
        &self,
        source: AudioSource<'_>,
        range: Option<TimeRange>,
    ) -> Result<Loudness, Error> {
        let span = journal::operation!("loudness", source.path);
        journal::timed(&span, || self.read(source, range))
    }

    /// La sonie intégrée et la crête vraie de chaque tranche de 100 ms
    /// du fichier `input` — un mix rendu, hors de l'index (SV-450).
    ///
    /// Bloque le fil appelant le temps du processus, au plus `timeout`.
    ///
    /// # Errors
    ///
    /// [`Error::NotFound`] si le fichier n'est pas là ; [`Error::Timeout`]
    /// au-delà du délai ; [`Error::Unreadable`] quand ffmpeg refuse le
    /// fichier ou que son résumé ne se lit pas.
    pub fn measure_mix(&self, input: &Path) -> Result<MixLevels, Error> {
        let span = journal::operation!("mix_loudness", input);
        let command = mix::command(&self.ffmpeg, input, self.timeout);
        journal::timed(&span, || mix::measure(&command, input))
    }

    fn read(&self, source: AudioSource<'_>, range: Option<TimeRange>) -> Result<Loudness, Error> {
        let unsupported = |reason: String| Error::Unsupported {
            path: source.path.to_path_buf(),
            reason,
        };
        let audible = source.info.streams.iter();
        if !audible
            .into_iter()
            .any(|stream| matches!(stream, Stream::Audio { .. }))
        {
            return Err(unsupported("aucun flux audio".to_owned()));
        }
        let length = match range {
            None => source.info.duration,
            Some(range) if range.start().num() >= 0 && range.end() <= source.info.duration => {
                range.duration()
            }
            Some(range) => {
                let (start, end) = (range.start(), range.end());
                return Err(unsupported(format!("plage [{start}, {end}) hors du média")));
            }
        };
        launch::check_exists(source.path)?;
        let args = arguments(source.path, range.map(|range| range.start()), length);
        let command = Command::new(&self.ffmpeg, args, self.timeout);
        let output = launch::block_on(source.path, launch::run(&command, source.path))?;
        summary::read(&output.stderr).ok_or_else(|| {
            let detail = "résumé d'ebur128 illisible";
            launch::unreadable(
                source.path,
                std::io::Error::new(std::io::ErrorKind::InvalidData, detail),
            )
        })
    }
}

impl LoudnessMeter for FfmpegLoudnessMeter {
    fn measure_loudness(
        &self,
        entry: &MediaEntry,
        range: Option<TimeRange>,
    ) -> Result<Loudness, Error> {
        self.measure(AudioSource::from(entry), range)
    }

    fn measure_mix(&self, input: &Path) -> Result<MixLevels, Error> {
        Self::measure_mix(self, input)
    }
}

/// La ligne de commande, `start` le début de la plage s'il y en a une.
fn arguments(input: &Path, start: Option<Timecode>, length: Timecode) -> Vec<OsString> {
    let mut args: Vec<OsString> = ["-hide_banner", "-nostats", "-v", "info"]
        .map(OsString::from)
        .into();
    if let Some(start) = start {
        args.extend(["-ss".into(), seconds(start).into()]);
    }
    args.extend(["-t".into(), seconds(length).into(), "-i".into()]);
    args.push(input.into());
    let filter = [
        "-map",
        "0:a:0",
        "-af",
        "ebur128=framelog=quiet:peak=sample",
        "-f",
        "null",
        "-",
    ];
    args.extend(filter.map(OsString::from));
    args
}

/// `t` en secondes et microsecondes, tronqué vers zéro.
fn seconds(t: Timecode) -> String {
    const MICROS: i128 = 1_000_000;
    let micros = i128::from(t.num()) * MICROS / i128::from(t.den().get());
    format!("{}.{:06}", micros / MICROS, micros % MICROS)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_range_seeks_before_the_input_and_reads_the_first_audio_stream()
    -> Result<(), Box<dyn std::error::Error>> {
        let args = arguments(
            Path::new("in.wav"),
            Some(Timecode::new(3, 2)?),
            Timecode::new(2, 1)?,
        );
        let line = Command::new("ffmpeg", args, Duration::from_secs(1)).to_string();
        assert_eq!(
            line,
            "ffmpeg -hide_banner -nostats -v info -ss 1.500000 -t 2.000000 -i in.wav -map 0:a:0 \
             -af ebur128=framelog=quiet:peak=sample -f null -"
        );
        Ok(())
    }
}
