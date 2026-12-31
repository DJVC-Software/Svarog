//! Le pont entre ce que la sonde décrit ([`MediaInfo`]) et ce que la
//! timeline en lit ([`MediaRef`]) : une durée, une cadence, des canaux.
//!
//! La timeline ne connaît qu'un flux vidéo et un flux audio par média. Quand
//! le conteneur en porte plusieurs, c'est le premier de chaque sorte, dans
//! l'ordre du conteneur, qui compte : c'est celui que les lecteurs jouent
//! par défaut, et c'est un choix qui doit se lire ici, pas se deviner. Poser
//! une autre piste audio d'un fichier multilingue est une décision de clip
//! qu'aucun ticket ne nomme encore.

use svarog_timeline::{FrameRate, MediaId, MediaRef};

use crate::domain::{MediaInfo, Stream};

/// Ce que la timeline lit de `info`, sous l'identifiant `id`.
pub(super) fn media_ref(id: MediaId, info: &MediaInfo) -> MediaRef {
    MediaRef {
        id,
        duration: info.duration,
        has_video: info
            .streams
            .iter()
            .any(|stream| matches!(stream, Stream::Video { .. })),
        audio_channels: first_audio_channels(&info.streams).unwrap_or(0),
        frame_rate: first_frame_rate(&info.streams),
    }
}

fn first_frame_rate(streams: &[Stream]) -> Option<FrameRate> {
    streams.iter().find_map(|stream| match stream {
        Stream::Video { frame_rate, .. } => Some(*frame_rate),
        Stream::Audio { .. } | Stream::Subtitle { .. } => None,
    })
}

fn first_audio_channels(streams: &[Stream]) -> Option<u8> {
    streams.iter().find_map(|stream| match stream {
        Stream::Audio { channels, .. } => Some(*channels),
        Stream::Video { .. } | Stream::Subtitle { .. } => None,
    })
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{IdGen, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn video(frame_rate: FrameRate) -> Stream {
        Stream::Video {
            codec: "h264".to_owned(),
            width: 1280,
            height: 720,
            frame_rate,
            pixel_format: "yuv420p".to_owned(),
            color: None,
        }
    }

    fn audio(channels: u8) -> Stream {
        Stream::Audio {
            codec: "aac".to_owned(),
            sample_rate: 48_000,
            channels,
            layout: None,
            language: None,
        }
    }

    fn subtitle() -> Stream {
        Stream::Subtitle {
            codec: "subrip".to_owned(),
            language: None,
        }
    }

    /// Média de 7 s sous l'identifiant 0, avec ces flux.
    fn bridge(streams: Vec<Stream>) -> Result<MediaRef, Box<dyn StdError>> {
        let mut ids = IdGen::new();
        let info = MediaInfo {
            container: "matroska".to_owned(),
            duration: Timecode::new(7, 1)?,
            streams,
            sequence: None,
        };
        Ok(media_ref(ids.fresh()?, &info))
    }

    #[test]
    fn a_video_with_sound_keeps_its_duration_rate_and_channels() -> TestResult {
        let reference = bridge(vec![subtitle(), video(FrameRate::FPS_29_97), audio(2)])?;
        assert_eq!(format!("{:?}", reference.id), "MediaId(0)");
        assert_eq!(reference.duration, Timecode::new(14, 2)?);
        assert!(reference.has_video);
        assert_eq!(reference.audio_channels, 2);
        assert_eq!(reference.frame_rate, Some(FrameRate::new(30_000, 1_001)?));
        Ok(())
    }

    #[test]
    fn a_sound_only_media_has_no_image_and_no_rate() -> TestResult {
        let reference = bridge(vec![audio(6)])?;
        assert!(!reference.has_video);
        assert_eq!(reference.frame_rate, None);
        assert_eq!(reference.audio_channels, 6);
        Ok(())
    }

    #[test]
    fn a_silent_video_has_zero_channels() -> TestResult {
        let reference = bridge(vec![video(FrameRate::FPS_50)])?;
        assert!(reference.has_video);
        assert_eq!(reference.audio_channels, 0);
        assert_eq!(reference.frame_rate, Some(FrameRate::new(100, 2)?));
        Ok(())
    }

    #[test]
    fn the_first_stream_of_each_kind_in_container_order_counts() -> TestResult {
        let reference = bridge(vec![
            audio(1),
            video(FrameRate::FPS_25),
            audio(6),
            video(FrameRate::FPS_60),
        ])?;
        assert_eq!(
            reference.audio_channels, 1,
            "la première piste audio, pas la plus riche"
        );
        assert_eq!(reference.frame_rate, Some(FrameRate::new(25, 1)?));
        Ok(())
    }
}
