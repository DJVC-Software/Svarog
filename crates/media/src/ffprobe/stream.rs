//! Un flux brut de ffprobe vers un [`Stream`] du domaine, ou rien.
//!
//! Ce qui ne se joue pas — flux `data`, pièces jointes, pochette — est écarté
//! ici, avant le domaine. Ce qui se joue mais manque d'une dimension ou d'un
//! canal lui est rapporté tel quel (zéro) : c'est lui qui refuse, avec sa
//! raison ([`crate::MediaInfo::new`]). Un champ que le moteur exige et que
//! ffprobe n'imprime pas — codec, cadence, format de pixels — est un
//! [`Error::Unsupported`] qui nomme le flux et le champ.

use std::path::Path;

use svarog_timeline::FrameRate;

use crate::domain::{ColorInfo, ColorRange, Error, Stream};

use super::output::RawStream;

/// `None` : un flux que rien ne pose sur une piste — `data`, `attachment`
/// (les polices d'un mkv), ou une pochette de mp3/m4a, image rangée dans un
/// flux vidéo.
pub(super) fn stream(path: &Path, raw: RawStream) -> Result<Option<Stream>, Error> {
    let stream = match raw.codec_type.as_deref() {
        Some("video") if raw.disposition.attached_pic == 0 => video(path, raw)?,
        Some("audio") => audio(path, raw)?,
        Some("subtitle") => subtitle(path, raw)?,
        _ => return Ok(None),
    };
    Ok(Some(stream))
}

pub(super) fn unsupported(path: &Path, reason: String) -> Error {
    Error::Unsupported {
        path: path.to_path_buf(),
        reason,
    }
}

fn video(path: &Path, raw: RawStream) -> Result<Stream, Error> {
    let codec = codec(path, &raw)?;
    let color = color(&raw);
    let rate_text = raw.r_frame_rate.as_deref().unwrap_or("absente");
    let frame_rate = frame_rate(rate_text).ok_or_else(|| {
        unsupported(
            path,
            format!("flux vidéo {codec} : cadence « {rate_text} »"),
        )
    })?;
    let pixel_format = raw.pix_fmt.ok_or_else(|| {
        unsupported(
            path,
            format!("flux vidéo {codec} : format de pixels inconnu"),
        )
    })?;
    Ok(Stream::Video {
        codec,
        width: raw.width.unwrap_or(0),
        height: raw.height.unwrap_or(0),
        frame_rate,
        pixel_format,
        color,
    })
}

fn audio(path: &Path, raw: RawStream) -> Result<Stream, Error> {
    let codec = codec(path, &raw)?;
    let sample_rate = match raw.sample_rate.as_deref() {
        None => 0,
        Some(text) => text.parse().map_err(|_| {
            unsupported(
                path,
                format!("flux audio {codec} : fréquence « {text} » illisible"),
            )
        })?,
    };
    let channels = match raw.channels {
        None => 0,
        Some(count) => u8::try_from(count)
            .map_err(|_| unsupported(path, format!("flux audio {codec} : {count} canaux")))?,
    };
    Ok(Stream::Audio {
        codec,
        sample_rate,
        channels,
        layout: raw.channel_layout,
        language: raw.tags.language.filter(|language| language != "und"),
    })
}

// `und` est « indéterminé » en ISO 639-2 : ffprobe l'écrit quand le conteneur
// n'étiquette rien, et le domaine veut `None` dans ce cas.
fn subtitle(path: &Path, raw: RawStream) -> Result<Stream, Error> {
    Ok(Stream::Subtitle {
        codec: codec(path, &raw)?,
        language: raw.tags.language.filter(|language| language != "und"),
    })
}

fn codec(path: &Path, raw: &RawStream) -> Result<String, Error> {
    raw.codec_name
        .clone()
        .ok_or_else(|| unsupported(path, format!("flux {} sans codec", raw.index)))
}

// `tv` et `pc` sont les deux valeurs que ffprobe imprime ; toute autre est
// une plage qu'on ne connaît pas, donc non étiquetée.
fn color(raw: &RawStream) -> Option<ColorInfo> {
    let range = match raw.color_range.as_deref() {
        Some("tv") => Some(ColorRange::Limited),
        Some("pc") => Some(ColorRange::Full),
        _ => None,
    };
    let info = ColorInfo {
        primaries: raw.color_primaries.clone(),
        transfer: raw.color_transfer.clone(),
        matrix: raw.color_space.clone(),
        range,
    };
    let untagged = ColorInfo {
        primaries: None,
        transfer: None,
        matrix: None,
        range: None,
    };
    (info != untagged).then_some(info)
}

// `r_frame_rate` est la base des trames, rationnelle (`30000/1001`) ;
// `avg_frame_rate` est une moyenne, `0/0` sur l'audio et fausse sur une
// cadence variable. Un `0/0` ici est refusé par `FrameRate::new`.
fn frame_rate(text: &str) -> Option<FrameRate> {
    let (num, den) = text.split_once('/')?;
    FrameRate::new(num.parse().ok()?, den.parse().ok()?).ok()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn convert(json: &str) -> Result<Result<Option<Stream>, Error>, serde_json::Error> {
        Ok(stream(Path::new("clip.mkv"), serde_json::from_str(json)?))
    }

    fn refusal(json: &str) -> Result<String, Box<dyn StdError>> {
        match convert(json)? {
            Err(Error::Unsupported { reason, .. }) => Ok(reason),
            other => Err(format!("attendu Unsupported, obtenu {other:?}").into()),
        }
    }

    #[test]
    fn a_video_stream_takes_its_rate_from_r_frame_rate_and_its_color_tags() -> TestResult {
        let stream = convert(
            r#"{ "codec_type": "video", "codec_name": "h264", "width": 1920, "height": 1080,
                 "pix_fmt": "yuv420p", "r_frame_rate": "30000/1001", "avg_frame_rate": "2997/100",
                 "color_range": "tv", "color_space": "bt709", "color_primaries": "bt709" }"#,
        )??;
        assert_eq!(
            stream,
            Some(Stream::Video {
                codec: "h264".to_owned(),
                width: 1920,
                height: 1080,
                frame_rate: FrameRate::FPS_29_97,
                pixel_format: "yuv420p".to_owned(),
                color: Some(ColorInfo {
                    primaries: Some("bt709".to_owned()),
                    transfer: None,
                    matrix: Some("bt709".to_owned()),
                    range: Some(ColorRange::Limited),
                }),
            })
        );
        Ok(())
    }

    #[test]
    fn a_video_without_any_color_tag_has_no_color_info() -> TestResult {
        let stream = convert(
            r#"{ "codec_type": "video", "codec_name": "h264", "width": 16, "height": 9,
                 "pix_fmt": "yuv420p", "r_frame_rate": "25/1", "color_range": "unknown" }"#,
        )??;
        assert!(
            matches!(stream, Some(Stream::Video { color: None, .. })),
            "{stream:?}"
        );
        Ok(())
    }

    #[test]
    fn an_audio_stream_reads_its_quoted_sample_rate_and_a_subtitle_its_language() -> TestResult {
        assert_eq!(
            convert(
                r#"{ "codec_type": "audio", "codec_name": "aac", "sample_rate": "48000",
                     "channels": 2, "channel_layout": "stereo", "tags": { "language": "fra" } }"#
            )??,
            Some(Stream::Audio {
                codec: "aac".to_owned(),
                sample_rate: 48_000,
                channels: 2,
                layout: Some("stereo".to_owned()),
                language: Some("fra".to_owned()),
            })
        );
        assert_eq!(
            convert(
                r#"{ "codec_type": "subtitle", "codec_name": "subrip", "tags": { "language": "srp" } }"#
            )??,
            Some(Stream::Subtitle {
                codec: "subrip".to_owned(),
                language: Some("srp".to_owned()),
            })
        );
        assert_eq!(
            convert(
                r#"{ "codec_type": "subtitle", "codec_name": "mov_text", "tags": { "language": "und" } }"#
            )??,
            Some(Stream::Subtitle {
                codec: "mov_text".to_owned(),
                language: None,
            })
        );
        Ok(())
    }

    #[test]
    fn data_attachments_and_cover_art_are_dropped() -> TestResult {
        assert_eq!(
            convert(r#"{ "codec_type": "data", "codec_name": "bin_data" }"#)??,
            None
        );
        assert_eq!(
            convert(r#"{ "codec_type": "attachment", "codec_name": "ttf" }"#)??,
            None
        );
        assert_eq!(convert(r#"{ "index": 1 }"#)??, None, "sans type");
        assert_eq!(
            convert(
                r#"{ "codec_type": "video", "codec_name": "png", "width": 600, "height": 600,
                     "pix_fmt": "rgb24", "r_frame_rate": "90000/1", "disposition": { "attached_pic": 1 } }"#
            )??,
            None,
            "une pochette"
        );
        Ok(())
    }

    #[test]
    fn a_missing_codec_rate_or_pixel_format_is_unsupported_and_named() -> TestResult {
        assert_eq!(
            refusal(r#"{ "index": 2, "codec_type": "audio" }"#)?,
            "flux 2 sans codec"
        );
        assert_eq!(
            refusal(
                r#"{ "codec_type": "video", "codec_name": "h264", "r_frame_rate": "0/0", "pix_fmt": "yuv420p" }"#
            )?,
            "flux vidéo h264 : cadence « 0/0 »"
        );
        assert_eq!(
            refusal(r#"{ "codec_type": "video", "codec_name": "h264", "pix_fmt": "yuv420p" }"#)?,
            "flux vidéo h264 : cadence « absente »"
        );
        assert_eq!(
            refusal(r#"{ "codec_type": "video", "codec_name": "h264", "r_frame_rate": "25/1" }"#)?,
            "flux vidéo h264 : format de pixels inconnu"
        );
        assert_eq!(
            refusal(
                r#"{ "codec_type": "audio", "codec_name": "aac", "sample_rate": "N/A", "channels": 1 }"#
            )?,
            "flux audio aac : fréquence « N/A » illisible"
        );
        Ok(())
    }
}
