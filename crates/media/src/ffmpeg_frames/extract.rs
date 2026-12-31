//! Le processus `ffmpeg` d'une trame : sa ligne de commande, son
//! lancement, ce que ses sorties veulent dire.
//!
//! ```text
//! ffmpeg -v error -ss <t − 1 s> -i <média> -ss <1 s> -map 0:v:0 -frames:v 1
//!        -f rawvideo -pix_fmt rgba -s <W>x<H> pipe:1
//! ```
//!
//! `-map 0:v:0` : le premier flux vidéo, celui dont la sonde a donné les
//! dimensions, plutôt que celui que ffmpeg choisirait seul (le plus grand).
//! La capture de stdout est bornée à `W × H × 4` octets, la longueur de la
//! trame ; ce qui dépasserait est lu puis jeté, et [`Frame::new`] refuse
//! tout compte qui n'est pas exactement celui-là.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use bytes::Bytes;
use svarog_platform::process::Command;
use svarog_timeline::Timecode;

use crate::domain::{Error, ImageSequence};
use crate::frame::{Frame, FrameLayout};
use crate::input;
use crate::launch;

use super::seek::Seek;

/// Une trame à extraire : le média, l'instant, la disposition à rendre, et
/// de quoi lancer ffmpeg — sans la sonde, pour passer sur un fil dédié sans
/// exiger d'elle qu'elle soit `Sync`.
pub(super) struct Extraction<'a> {
    pub ffmpeg: &'a Path,
    pub timeout: Duration,
    pub media: &'a Path,
    /// Une image fixe, lue en boucle pour qu'un instant quelconque de sa
    /// durée nominale la trouve (`domain/still.rs`).
    pub still: bool,
    /// La suite d'images que le média est, dont la cadence et le premier
    /// numéro précèdent `-i` (`input.rs`, SV-433).
    pub sequence: Option<ImageSequence>,
    pub t: Timecode,
    pub layout: FrameLayout,
}

impl Extraction<'_> {
    /// Lance ffmpeg et lit la trame sur sa sortie, au plus `timeout`.
    pub(super) async fn run(&self) -> Result<Frame, Error> {
        let mut command = Command::new(self.ffmpeg, self.arguments(), self.timeout);
        command.capture_limit = self.layout.byte_len();
        let output = launch::run(&command, self.media).await?;
        // Un instant après la dernière image mais avant la fin du conteneur :
        // ffmpeg n'a rien à rendre et le dit par une sortie vide, pas par un
        // code d'erreur.
        if output.stdout.is_empty() {
            return Err(Error::Unsupported {
                path: self.media.to_path_buf(),
                reason: format!("aucune image à l'instant {}", self.t),
            });
        }
        Frame::new(self.layout, Bytes::from(output.stdout), self.t)
    }

    fn arguments(&self) -> Vec<OsString> {
        let seek = Seek::split(self.t);
        let size = format!("{}x{}", self.layout.width, self.layout.height);
        let looped: &[&str] = if self.still { &["-loop", "1"] } else { &[] };
        let seeking = ["-v", "error", "-ss", seek.coarse.as_str()];
        let sequence = self
            .sequence
            .map(input::sequence_options)
            .into_iter()
            .flatten();
        let before_input = seeking
            .iter()
            .chain(looped)
            .map(OsString::from)
            .chain(sequence)
            .chain([OsString::from("-i")]);
        let after_input = [
            "-ss",
            seek.fine.as_str(),
            "-map",
            "0:v:0",
            "-frames:v",
            "1",
            "-f",
            "rawvideo",
            "-pix_fmt",
            "rgba",
            "-s",
            size.as_str(),
            "pipe:1",
        ];
        before_input
            .chain(std::iter::once(self.media.as_os_str().to_owned()))
            .chain(after_input.iter().map(OsString::from))
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::frame::PixelFormat;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn the_command_line_seeks_in_two_steps_and_asks_one_raw_rgba_frame() -> TestResult {
        let job = Extraction {
            ffmpeg: Path::new("ffmpeg"),
            timeout: Duration::ZERO,
            media: Path::new("clip.mp4"),
            still: false,
            sequence: None,
            t: Timecode::new(5, 1)?,
            layout: FrameLayout {
                width: 960,
                height: 540,
                format: PixelFormat::Rgba8,
            },
        };
        let line = Command::new(job.ffmpeg, job.arguments(), job.timeout).to_string();
        assert_eq!(
            line,
            "ffmpeg -v error -ss 4.000000 -i clip.mp4 -ss 1.000000 -map 0:v:0 -frames:v 1 \
             -f rawvideo -pix_fmt rgba -s 960x540 pipe:1"
        );
        Ok(())
    }

    /// Tue : une image fixe lue sans boucle, où `-ss` ne trouverait rien
    /// après sa première trame.
    #[test]
    fn a_still_image_is_read_in_a_loop() -> TestResult {
        let job = Extraction {
            ffmpeg: Path::new("ffmpeg"),
            timeout: Duration::ZERO,
            media: Path::new("logo.png"),
            still: true,
            sequence: None,
            t: Timecode::new(5, 1)?,
            layout: FrameLayout {
                width: 64,
                height: 48,
                format: PixelFormat::Rgba8,
            },
        };
        let line = Command::new(job.ffmpeg, job.arguments(), job.timeout).to_string();
        assert!(
            line.starts_with("ffmpeg -v error -ss 4.000000 -loop 1 -i logo.png -ss 1.000000"),
            "{line}"
        );
        Ok(())
    }
}
