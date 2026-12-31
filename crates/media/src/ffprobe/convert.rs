//! De la sortie brute de ffprobe (`output.rs`) vers [`MediaInfo`] : ce que
//! le moteur veut savoir, rien du format interne.
//!
//! Le conteneur garde le nom que ffprobe lui donne, alias compris
//! (`mov,mp4,m4a,3gp,3g2,mj2`) : c'est le nom du démultiplexeur, celui que
//! `ffmpeg -f` accepte, et on ne devine pas lequel des alias est « le vrai ».
//! La durée est celle de `format` ; sans elle (flux élémentaire brut), le
//! moteur ne sait pas borner un clip et refuse — sauf pour une image
//! fixe, qui reçoit sa durée nominale (`domain/still.rs`, SV-401). Chaque flux passe par
//! `stream.rs` ; le domaine juge le tout ([`MediaInfo::new`]).

use std::path::Path;

use svarog_timeline::Timecode;

use crate::domain::{Error, MediaInfo, STILL_SECONDS, is_still_container};

use super::output::Output;
use super::stream::{stream, unsupported};

/// La description du média, ou ce qui empêche de la donner.
pub(super) fn media_info(path: &Path, output: Output) -> Result<MediaInfo, Error> {
    let duration = match output.format.duration {
        Some(text) => Timecode::from_decimal(&text)
            .map_err(|_| unsupported(path, format!("durée « {text} » illisible")))?,
        None if is_still_container(&output.format.format_name) => {
            Timecode::new(STILL_SECONDS, 1)
                .map_err(|_| unsupported(path, "durée d'image fixe".to_owned()))?
        }
        None => return Err(unsupported(path, "durée inconnue".to_owned())),
    };
    let streams = output
        .streams
        .into_iter()
        .filter_map(|raw| stream(path, raw).transpose())
        .collect::<Result<Vec<_>, _>>()?;
    MediaInfo::new(path, output.format.format_name, duration, streams)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::FrameRate;

    use crate::domain::Stream;

    use super::super::output::parse;
    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn convert(json: &str) -> Result<Result<MediaInfo, Error>, serde_json::Error> {
        Ok(media_info(Path::new("clip.mkv"), parse(json.as_bytes())?))
    }

    fn refusal(json: &str) -> Result<String, Box<dyn StdError>> {
        match convert(json)? {
            Err(Error::Unsupported { reason, .. }) => Ok(reason),
            other => Err(format!("attendu Unsupported, obtenu {other:?}").into()),
        }
    }

    #[test]
    fn a_container_keeps_its_name_its_exact_duration_and_its_playable_streams() -> TestResult {
        let info = convert(
            r#"{ "streams": [
                { "index": 0, "codec_type": "video", "codec_name": "h264", "width": 1920,
                  "height": 1080, "pix_fmt": "yuv420p", "r_frame_rate": "25/1" },
                { "index": 1, "codec_type": "data", "codec_name": "bin_data" },
                { "index": 2, "codec_type": "audio", "codec_name": "aac", "sample_rate": "48000",
                  "channels": 2, "channel_layout": "stereo" }
              ], "format": { "format_name": "matroska,webm", "duration": "5.04" } }"#,
        )??;
        assert_eq!(info.container, "matroska,webm");
        assert_eq!(info.duration, Timecode::new(126, 25)?);
        assert_eq!(
            info.streams,
            [
                Stream::Video {
                    codec: "h264".to_owned(),
                    width: 1920,
                    height: 1080,
                    frame_rate: FrameRate::FPS_25,
                    pixel_format: "yuv420p".to_owned(),
                    color: None,
                },
                Stream::Audio {
                    codec: "aac".to_owned(),
                    sample_rate: 48_000,
                    channels: 2,
                    layout: Some("stereo".to_owned()),
                    language: None,
                },
            ]
        );
        Ok(())
    }

    #[test]
    fn a_missing_or_unreadable_duration_is_unsupported() -> TestResult {
        let streams = r#""streams": [{ "codec_type": "audio", "codec_name": "aac", "sample_rate": "48000", "channels": 1 }]"#;
        assert_eq!(
            refusal(&format!(
                r#"{{ {streams}, "format": {{ "format_name": "aac" }} }}"#
            ))?,
            "durée inconnue"
        );
        assert_eq!(
            refusal(&format!(
                r#"{{ {streams}, "format": {{ "format_name": "aac", "duration": "N/A" }} }}"#
            ))?,
            "durée « N/A » illisible"
        );
        Ok(())
    }

    /// Tue : un logo refusé à l'import faute de durée, ou une durée
    /// nominale prêtée à un flux brut qui n'est pas une image.
    #[test]
    fn a_still_image_without_duration_gets_its_nominal_duration() -> TestResult {
        let info = convert(
            r#"{ "streams": [{ "codec_type": "video", "codec_name": "png", "width": 64, "height": 48,
                 "r_frame_rate": "25/1", "pix_fmt": "rgba" }],
                 "format": { "format_name": "png_pipe" } }"#,
        )??;
        assert_eq!(info.duration, Timecode::new(86_400, 1)?);
        assert!(info.is_still());
        Ok(())
    }

    #[test]
    fn missing_dimensions_and_channels_are_left_to_the_domain() -> TestResult {
        let format = r#""format": { "format_name": "avi", "duration": "1" }"#;
        assert_eq!(
            refusal(&format!(
                r#"{{ "streams": [{{ "codec_type": "video", "codec_name": "h264", "r_frame_rate": "25/1", "pix_fmt": "yuv420p" }}], {format} }}"#
            ))?,
            "flux vidéo h264 : résolution nulle 0x0"
        );
        assert_eq!(
            refusal(&format!(
                r#"{{ "streams": [{{ "codec_type": "audio", "codec_name": "aac", "sample_rate": "48000" }}], {format} }}"#
            ))?,
            "flux audio aac sans canal"
        );
        assert_eq!(
            refusal(&format!(
                r#"{{ "streams": [{{ "codec_type": "subtitle", "codec_name": "subrip" }}], {format} }}"#
            ))?,
            "ni vidéo ni audio"
        );
        Ok(())
    }
}
