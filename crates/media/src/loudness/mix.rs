//! La mesure d'un mix rendu (SV-450) : sa sonie intégrée, et la crête
//! vraie de chaque tranche de 100 ms, ce que le contrôle du mix date.
//!
//! `ffmpeg -hide_banner -nostats -v verbose -i <in> -map 0:a:0
//! -af ebur128=framelog=verbose:peak=true -f null -`. Au niveau
//! `verbose`, `ebur128` écrit une ligne par tranche de 100 ms, dont
//! `FTPK:` donne la crête vraie de la tranche, une valeur par canal ; le
//! résumé de la fin donne la sonie intégrée. Le fichier est un rendu, pas
//! un média de l'index : il n'est ni sondé ni retenu.
//!
//! **La capture est élargie** : une ligne par tranche pèse environ deux
//! cents octets, et la capture par défaut d'un processus (1 Mio) ne
//! tiendrait que huit minutes de mix, le résumé de la fin perdu.

use std::ffi::OsString;
use std::path::Path;

use svarog_platform::process::Command;
use svarog_timeline::MixLevels;

use crate::domain::Error;
use crate::launch;

use super::summary;

/// Ce que la mesure d'un mix capture de stderr : une heure de tranches,
/// avec de la marge.
const CAPTURE: usize = 16 * 1024 * 1024;

/// Ce que `stderr` dit d'un mix ; `None` sans sonie intégrée lisible.
pub(super) fn read(stderr: &[u8]) -> Option<MixLevels> {
    let text = String::from_utf8_lossy(stderr);
    let integrated = summary::read(stderr)?.integrated;
    let frame_peaks = text.lines().filter_map(frame_values).map(loudest).collect();
    Some(MixLevels {
        integrated,
        frame_peaks,
    })
}

/// Les crêtes vraies, une par canal, d'une ligne de tranche ; `None` pour
/// une ligne qui n'en est pas une.
fn frame_values(line: &str) -> Option<&str> {
    let (_, rest) = line.split_once("FTPK:")?;
    rest.split_once("dBFS").map(|(values, _)| values)
}

/// La plus haute des crêtes de `values`, en dixièmes ; `None` pour une
/// tranche silencieuse, dont chaque canal est à `-inf`.
fn loudest(values: &str) -> Option<i32> {
    values.split_whitespace().filter_map(summary::tenths).max()
}

/// La commande qui mesure `input`, en `timeout` au plus.
pub(super) fn command(ffmpeg: &Path, input: &Path, timeout: std::time::Duration) -> Command {
    let mut args: Vec<OsString> = ["-hide_banner", "-nostats", "-v", "verbose", "-i"]
        .map(OsString::from)
        .into();
    args.push(input.into());
    let filter = [
        "-map",
        "0:a:0",
        "-af",
        "ebur128=framelog=verbose:peak=true",
        "-f",
        "null",
        "-",
    ];
    args.extend(filter.map(OsString::from));
    let mut command = Command::new(ffmpeg, args, timeout);
    command.capture_limit = CAPTURE;
    command
}

/// La mesure de `input`, bloquante.
pub(super) fn measure(command: &Command, input: &Path) -> Result<MixLevels, Error> {
    launch::check_exists(input)?;
    let output = launch::block_on(input, launch::run(command, input))?;
    read(&output.stderr).ok_or_else(|| {
        let detail = "résumé d'ebur128 illisible";
        launch::unreadable(
            input,
            std::io::Error::new(std::io::ErrorKind::InvalidData, detail),
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    const LOG: &str = "[Parsed_ebur128_0 @ 0x1] t: 0.0999773  TARGET:-23 LUFS    M:-120.7 \
        S:-120.7     I: -70.0 LUFS       LRA:   0.0 LU  FTPK: -inf -inf dBFS  TPK: -inf -inf dBFS\n\
        [Parsed_ebur128_0 @ 0x1] t: 0.199977   TARGET:-23 LUFS    M: -21.8 S:-120.7     \
        I: -21.8 LUFS       LRA:   0.0 LU  FTPK: -18.1 -0.4 dBFS  TPK: -18.1 -0.4 dBFS\n\
        [Parsed_ebur128_0 @ 0x1] Summary:\n\n  Integrated loudness:\n    I:         -15.2 LUFS\n\
        \n  True peak:\n    Peak:       -0.4 dBFS\n";

    #[test]
    fn each_frame_keeps_its_loudest_channel_and_the_summary_its_integrated_loudness() {
        let read = read(LOG.as_bytes());
        let expected = MixLevels {
            integrated: -152,
            frame_peaks: vec![None, Some(-4)],
        };
        assert_eq!(read, Some(expected));
    }

    #[test]
    fn the_command_reads_every_frame_and_the_true_peak() {
        let command = command(
            Path::new("ffmpeg"),
            Path::new("mix.mp4"),
            std::time::Duration::from_secs(1),
        );
        assert_eq!(
            command.to_string(),
            "ffmpeg -hide_banner -nostats -v verbose -i mix.mp4 -map 0:a:0 \
             -af ebur128=framelog=verbose:peak=true -f null -"
        );
        assert!(command.capture_limit > 1024 * 1024);
    }
}
