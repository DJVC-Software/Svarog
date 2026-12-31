//! L'adaptateur ffmpeg du port [`FrameEncoder`] : la trame sur l'entrée
//! standard d'un processus, l'image sur sa sortie.
//!
//! ```text
//! ffmpeg -hide_banner -v error -f rawvideo -pix_fmt rgba -s 480x270 -i pipe:0
//!   -frames:v 1 -c:v libwebp -quality 75 -f webp pipe:1
//! ```
//!
//! **Aucun fichier.** La trame est déjà en mémoire, en RGBA brut : elle
//! part sur l'entrée de ffmpeg et l'image revient sur sa sortie. Un fichier
//! provisoire la ferait écrire puis relire — trois mébioctets et demi en
//! 1280 × 720 — pour rien.
//!
//! **Les qualités, de la meilleure à la plus basse** ([`QUALITIES`]) : un
//! processus par essai, et le premier qui tient sous le plafond est rendu.
//! 75 est le défaut de `libwebp` ; l'image ne perd davantage que si elle
//! dépasse. PNG n'a qu'un essai : sans perte, il n'a rien à céder.
//!
//! **Le canal alpha n'est pas écrit.** Une trame d'aperçu est opaque :
//! `libwebp` voit un alpha uniforme et ne l'écrit pas — l'image rendue est
//! un WebP simple, sans bloc `ALPH` —, et le PNG part en `rgb24`, un quart
//! de poids en moins.

use std::ffi::OsString;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use svarog_media::{Frame, PixelFormat, ThumbnailFormat};
use svarog_platform::process::Command;

use crate::domain::Error;
use crate::picture::{FrameEncoder, Picture};

use super::blocking::{block_on, millis};
use super::spawn_error;

/// Les qualités WebP essayées, dans l'ordre : de la meilleure à la plus
/// basse.
const QUALITIES: [u8; 3] = [75, 50, 25];

/// Ce qu'une image pèse au plus au-delà de deux fois sa trame brute : ses
/// en-têtes. WebP avec perte pèse bien moins que la trame, et le PNG de la
/// pire — du bruit — n'ajoute à ses octets RGB qu'un octet de filtre par
/// ligne et ses blocs. Une capture tronquée rendrait une image cassée sans
/// que rien ne le dise : la borne est large exprès.
const HEADROOM: usize = 64 * 1024;

/// L'encodage d'une trame par le ffmpeg du poste, un processus par essai.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegFrameEncoder {
    ffmpeg: PathBuf,
    format: ThumbnailFormat,
    timeout: Duration,
}

/// Un essai : un format, et pour WebP sa qualité.
#[derive(Debug, Clone, Copy)]
enum Attempt {
    WebP(u8),
    Png,
}

impl FfmpegFrameEncoder {
    /// L'encodage par `ffmpeg`, tel que
    /// [`FfmpegBinaries::ffmpeg`](svarog_media::FfmpegBinaries::ffmpeg) le
    /// rend, en `format` — celui que
    /// [`ThumbnailFormat::preferred`] choisit sur ces mêmes binaires.
    /// Au-delà de `timeout`, un essai est tué.
    #[must_use]
    pub const fn new(ffmpeg: PathBuf, format: ThumbnailFormat, timeout: Duration) -> Self {
        Self {
            ffmpeg,
            format,
            timeout,
        }
    }

    /// Le premier essai WebP qui tient en `ceiling` octets, de la meilleure
    /// qualité à la plus basse ; le dernier si aucun ne tient.
    fn fitted(&self, frame: &Frame, ceiling: usize) -> Result<Picture, Error> {
        let [best, rest @ ..] = QUALITIES;
        let mut picture = self.once(frame, Attempt::WebP(best))?;
        for quality in rest {
            if picture.bytes.len() <= ceiling {
                break;
            }
            picture = self.once(frame, Attempt::WebP(quality))?;
        }
        Ok(picture)
    }

    /// Un essai : ffmpeg lancé, la trame écrite sur son entrée, l'image lue
    /// sur sa sortie.
    fn once(&self, frame: &Frame, attempt: Attempt) -> Result<Picture, Error> {
        let mut line = Command::new(&self.ffmpeg, arguments(frame, attempt), self.timeout);
        line.capture_limit = frame.data.len().saturating_mul(2).saturating_add(HEADROOM);
        let output =
            block_on(line.run_with_input(&frame.data))?.map_err(|source| spawn_error(&source))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!(status = %output.status, %stderr, "image d'aperçu : ffmpeg a échoué");
            return Err(Error::Ffmpeg {
                status: output.status,
            });
        }
        let quality = match attempt {
            Attempt::WebP(quality) => Some(quality),
            Attempt::Png => None,
        };
        Ok(Picture {
            format: self.format,
            quality,
            bytes: output.stdout,
        })
    }
}

impl FrameEncoder for FfmpegFrameEncoder {
    /// Bloque le fil appelant le temps des essais, chacun au plus le délai
    /// reçu à la construction.
    ///
    /// # Errors
    ///
    /// Celles du port.
    fn encode(&self, frame: &Frame, ceiling: usize) -> Result<Picture, Error> {
        let started = Instant::now();
        let picture = match self.format {
            ThumbnailFormat::WebP => self.fitted(frame, ceiling)?,
            ThumbnailFormat::Png => self.once(frame, Attempt::Png)?,
        };
        tracing::info!(
            format = self.format.extension(),
            quality = picture.quality,
            bytes = picture.bytes.len(),
            width = frame.width,
            height = frame.height,
            ms = millis(started.elapsed()),
            "image d'aperçu"
        );
        Ok(picture)
    }
}

/// La ligne d'un essai : la trame brute sur `pipe:0`, l'image sur `pipe:1`.
fn arguments(frame: &Frame, attempt: Attempt) -> Vec<OsString> {
    let size = format!("{}x{}", frame.width, frame.height);
    let input = ["-hide_banner", "-v", "error", "-f", "rawvideo"];
    let raw = [
        "-pix_fmt",
        pixels(frame.format),
        "-s",
        &size,
        "-i",
        "pipe:0",
    ];
    let mut args: Vec<String> = input.into_iter().chain(raw).map(str::to_owned).collect();
    args.extend(["-frames:v", "1"].map(str::to_owned));
    match attempt {
        Attempt::WebP(quality) => {
            let quality = quality.to_string();
            let codec = [
                "-c:v",
                ThumbnailFormat::WebP.encoder(),
                "-quality",
                &quality,
            ];
            args.extend(codec.map(str::to_owned));
            args.extend(["-f", "webp"].map(str::to_owned));
        }
        Attempt::Png => {
            let codec = ["-pix_fmt", "rgb24", "-c:v", ThumbnailFormat::Png.encoder()];
            args.extend(codec.map(str::to_owned));
            args.extend(["-f", "image2pipe"].map(str::to_owned));
        }
    }
    args.push("pipe:1".to_owned());
    args.into_iter().map(OsString::from).collect()
}

/// Le nom que ffmpeg donne au format des pixels d'une trame.
const fn pixels(format: PixelFormat) -> &'static str {
    match format {
        PixelFormat::Rgba8 => "rgba",
        PixelFormat::Yuv420p => "yuv420p",
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use bytes::Bytes;
    use svarog_media::FrameLayout;
    use svarog_timeline::Timecode;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Une trame RGBA opaque de `width × height`, noire.
    fn black(width: u32, height: u32) -> Result<Frame, Box<dyn StdError>> {
        let layout = FrameLayout {
            width,
            height,
            format: PixelFormat::Rgba8,
        };
        let data = Bytes::from(vec![0_u8; layout.byte_len()]);
        Ok(Frame::new(layout, data, Timecode::new(0, 1)?)?)
    }

    fn line(frame: &Frame, attempt: Attempt) -> String {
        Command::new("ffmpeg", arguments(frame, attempt), Duration::ZERO).to_string()
    }

    #[test]
    fn a_webp_attempt_reads_raw_rgba_on_stdin_and_writes_one_picture_on_stdout() -> TestResult {
        assert_eq!(
            line(&black(480, 270)?, Attempt::WebP(60)),
            "ffmpeg -hide_banner -v error -f rawvideo -pix_fmt rgba -s 480x270 -i pipe:0 \
             -frames:v 1 -c:v libwebp -quality 60 -f webp pipe:1"
        );
        Ok(())
    }

    #[test]
    fn a_png_attempt_drops_the_alpha_channel_and_has_no_quality() -> TestResult {
        assert_eq!(
            line(&black(64, 36)?, Attempt::Png),
            "ffmpeg -hide_banner -v error -f rawvideo -pix_fmt rgba -s 64x36 -i pipe:0 \
             -frames:v 1 -pix_fmt rgb24 -c:v png -f image2pipe pipe:1"
        );
        Ok(())
    }
}
