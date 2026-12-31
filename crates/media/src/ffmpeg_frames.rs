//! Extraction d'une trame par processus `ffmpeg` (docs/INGENIERIE.md
//! § 2.5, premier temps) : le premier adaptateur de [`FrameSource`], celui
//! de `preview_frame`.
//!
//! Un processus par trame (`extract.rs`), lancé par `platform::process` :
//! tableau d'arguments, délai, ligne de commande journalisée et rejouable.
//! L'instant est cherché en deux temps — par l'index avant `-i`, en
//! décodant après — pour être rapide sans cesser d'être exact (`seek.rs`).
//! La trame arrive sur stdout en RGBA brut, aux dimensions que la classe
//! demandée dicte (`geometry.rs`) ; la lecture est bornée à `W × H × 4`
//! octets, et [`Frame::new`] refuse tout autre compte. `seek.rs` et
//! `geometry.rs` servent aussi aux vignettes (`thumbnails.rs`) : une
//! vignette est une trame `Thumbnail` que ffmpeg encode au lieu de la
//! rendre brute, au même instant écrit de la même façon.
//!
//! Avant ffmpeg, le média est sondé par le [`Prober`] reçu à la
//! construction : la trame a besoin des dimensions de la source pour toute
//! classe de résolution, et le port promet [`Error::Unsupported`] sans flux
//! vidéo ou au-delà de la durée — ffmpeg, lui, rend une sortie vide et un
//! code zéro dans ce cas. Deux processus par trame, donc ; le cache de
//! trames (SV-181) les amortit, et `docs/perf/media.md` chiffre chacun.
//!
//! Le port est synchrone et `platform::process` ne l'est pas : le pont est
//! celui de `launch.rs`, partagé avec la sonde et l'extraction audio.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use svarog_timeline::Timecode;

use crate::domain::{Error, MediaInfo, Stream};
use crate::frame::{Frame, FrameSize};
use crate::index::MediaEntry;
use crate::input;
use crate::journal;
use crate::launch;
use crate::port::{FrameSource, Prober};

use self::extract::Extraction;

mod extract;
pub(crate) mod geometry;
pub(crate) mod seek;

/// Source de trames par `ffmpeg`, un processus par trame.
///
/// # L'instant : `-ss` en deux temps
///
/// L'instant demandé — et celui de la vignette de
/// [`crate::FfmpegThumbnailer`] — s'écrit en deux arguments `-ss` :
///
/// ```text
/// ffmpeg -v error -ss <t − 1 s> -i <média> -ss <1 s> -map 0:v:0 -frames:v 1
///        -f rawvideo -pix_fmt rgba -s <W>x<H> pipe:1
/// ```
///
/// `-ss` avant `-i` est une recherche dans l'index du conteneur : le
/// démultiplexeur saute à un point de synchronisation sans décoder ce qui
/// précède — rapide, mais un index approximatif peut atterrir *après*
/// l'instant voulu, et ce qui a été sauté ne se rattrape plus. `-ss` après
/// `-i` compte en trames décodées depuis le point atteint : exact à la
/// trame, au prix du décodage de tout ce qu'il traverse. D'où les deux
/// temps : la recherche grossière vise une seconde *avant* l'instant,
/// `max(t − 1 s, 0)`, pour être sûre d'arriver en deçà, et la recherche
/// fine décode ce qui reste jusqu'à `t`. Le surcoût est borné à une seconde
/// de décodage — au-dessus de l'imprécision des index rencontrés, en
/// dessous d'un groupe d'images courant — et jamais le fichier depuis son
/// début. Les deux valeurs s'écrivent en secondes et microsecondes
/// tronquées, la résolution de ffmpeg lui-même, par un calcul entier
/// (ADR 0003). Avant tout processus, la source est sondée : sans flux
/// vidéo, ou si `t` atteint sa durée, c'est [`Error::Unsupported`] —
/// ffmpeg, lui, rendrait une sortie vide et un code zéro.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FfmpegFrameSource<P> {
    ffmpeg: PathBuf,
    prober: P,
    timeout: Duration,
}

impl<P: Prober> FfmpegFrameSource<P> {
    /// `ffmpeg` : tel que [`crate::FfmpegBinaries::ffmpeg`] le rend ;
    /// `prober` : sonde le média avant chaque extraction, pour ses
    /// dimensions et sa durée ; `timeout` : au-delà, le processus est tué et
    /// l'extraction rend [`Error::Timeout`].
    #[must_use]
    pub fn new(ffmpeg: PathBuf, prober: P, timeout: Duration) -> Self {
        Self {
            ffmpeg,
            prober,
            timeout,
        }
    }
}

impl<P: Prober> FrameSource for FfmpegFrameSource<P> {
    fn frame_at(&self, media: &Path, t: Timecode, size: FrameSize) -> Result<Arc<Frame>, Error> {
        // `extract_frame`, pas `frame_at` : le service ouvre déjà un span de
        // ce nom, dans lequel celui-ci s'emboîte.
        let span = journal::operation!("extract_frame", media, t = %t, size = ?size);
        journal::timed(&span, || {
            let info = self.prober.probe(media)?;
            self.extract(media, &info, (t, size))
        })
    }

    /// Sans sonde : la description de l'index dit dimensions, durée et,
    /// pour une suite d'images, sa cadence (SV-433).
    fn frame_of(
        &self,
        entry: &MediaEntry,
        t: Timecode,
        size: FrameSize,
    ) -> Result<Arc<Frame>, Error> {
        let media = entry.path.as_path();
        let span = journal::operation!("extract_frame", media, t = %t, size = ?size);
        journal::timed(&span, || {
            input::check_exists(media, &entry.info)?;
            self.extract(media, &entry.info, (t, size))
        })
    }
}

impl<P> FfmpegFrameSource<P> {
    /// La trame de `media`, décrit par `info`, à l'instant et dans la
    /// classe de `at`.
    fn extract(
        &self,
        media: &Path,
        info: &MediaInfo,
        (t, size): (Timecode, FrameSize),
    ) -> Result<Arc<Frame>, Error> {
        let (width, height) = video_dimensions(media, info)?;
        check_instant(media, t, info.duration)?;
        let job = Extraction {
            ffmpeg: &self.ffmpeg,
            timeout: self.timeout,
            media,
            still: info.is_still(),
            sequence: info.sequence,
            t,
            layout: geometry::layout(size, width, height),
        };
        let frame = launch::block_on(media, job.run())?;
        Ok(Arc::new(frame))
    }
}

pub(crate) fn video_dimensions(media: &Path, info: &MediaInfo) -> Result<(u32, u32), Error> {
    info.streams
        .iter()
        .find_map(|stream| match stream {
            Stream::Video { width, height, .. } => Some((*width, *height)),
            Stream::Audio { .. } | Stream::Subtitle { .. } => None,
        })
        .ok_or_else(|| Error::Unsupported {
            path: media.to_path_buf(),
            reason: "aucun flux vidéo".to_owned(),
        })
}

fn check_instant(media: &Path, t: Timecode, duration: Timecode) -> Result<(), Error> {
    if t.num() < 0 || t >= duration {
        return Err(Error::Unsupported {
            path: media.to_path_buf(),
            reason: format!("instant {t} hors de la durée {duration}"),
        });
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use svarog_timeline::FrameRate;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Verdict de `check_instant` sur `t` pour un média de 10 s.
    fn verdict(t: Timecode) -> Result<String, Box<dyn std::error::Error>> {
        let duration = Timecode::new(10, 1)?;
        Ok(check_instant(Path::new("clip.mp4"), t, duration)
            .map_or_else(|error| error.to_string(), |()| "accepté".to_owned()))
    }

    #[test]
    fn an_instant_before_the_duration_is_accepted() -> TestResult {
        assert_eq!(verdict(Timecode::new(0, 1)?)?, "accepté");
        assert_eq!(verdict(Timecode::new(999, 100)?)?, "accepté");
        Ok(())
    }

    #[test]
    fn an_instant_at_or_past_the_duration_or_negative_is_unsupported() -> TestResult {
        assert_eq!(
            verdict(Timecode::new(10, 1)?)?,
            "média clip.mp4 non pris en charge : instant 00:00:10.000 hors de la durée 00:00:10.000"
        );
        assert_eq!(
            verdict(Timecode::new(11, 1)?)?,
            "média clip.mp4 non pris en charge : instant 00:00:11.000 hors de la durée 00:00:10.000"
        );
        assert_eq!(
            verdict(Timecode::new(-1, 1)?)?,
            "média clip.mp4 non pris en charge : instant -00:00:01.000 hors de la durée 00:00:10.000"
        );
        Ok(())
    }

    fn audio() -> Stream {
        Stream::Audio {
            codec: "aac".to_owned(),
            sample_rate: 48_000,
            channels: 1,
            layout: None,
            language: None,
        }
    }

    fn video(width: u32, height: u32) -> Stream {
        Stream::Video {
            codec: "h264".to_owned(),
            width,
            height,
            frame_rate: FrameRate::FPS_25,
            pixel_format: "yuv420p".to_owned(),
            color: None,
        }
    }

    fn described(streams: Vec<Stream>) -> Result<MediaInfo, Box<dyn std::error::Error>> {
        Ok(MediaInfo::new(
            Path::new("clip.mp4"),
            "mov,mp4".to_owned(),
            Timecode::new(10, 1)?,
            streams,
        )?)
    }

    #[test]
    fn the_first_video_stream_gives_the_dimensions() -> TestResult {
        let info = described(vec![audio(), video(1280, 720), video(3840, 2160)])?;
        assert_eq!(video_dimensions(Path::new("clip.mp4"), &info)?, (1280, 720));
        Ok(())
    }

    #[test]
    fn a_media_without_video_stream_is_unsupported() -> TestResult {
        let info = described(vec![audio()])?;
        let refusal = video_dimensions(Path::new("clip.mp4"), &info)
            .map_or_else(|error| error.to_string(), |dims| format!("{dims:?}"));
        assert_eq!(
            refusal,
            "média clip.mp4 non pris en charge : aucun flux vidéo"
        );
        Ok(())
    }
}
