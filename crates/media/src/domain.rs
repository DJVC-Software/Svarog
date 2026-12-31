//! Ce qu'est un média sondé, et ce qu'il doit avoir pour que le moteur le
//! joue. Entités du crate (docs/INGENIERIE.md § 2.1) : la description ici,
//! ses flux dans `stream.rs`, ses erreurs dans `error.rs` ; le port
//! (`port.rs`) ne fait que les consommer.
//!
//! Un flux sans dimensions ne s'affiche pas, un flux sans canal ne se mixe
//! pas, un fichier qui n'a ni l'un ni l'autre n'a rien à poser sur une
//! piste : l'adaptateur qui sonde peut écarter un tel flux, mais s'il le
//! rapporte, il est refusé ici, avec la raison.
//!
//! La description voyage dans le fichier de projet avec l'index (SV-053) :
//! tout se sérialise par `derive`, le temps en `"num/den"` comme dans
//! `timeline`, chaque flux sous le nom de sa variante, et un champ inconnu
//! est refusé plutôt qu'ignoré.

use std::path::Path;

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

pub use self::audio_spec::{AudioFormat, AudioSpec};
pub use self::digest::{Digest, InvalidDigest};
pub use self::error::Error;
pub use self::fingerprint::MediaFingerprint;
pub use self::scene_threshold::{InvalidSceneThreshold, SceneThreshold};
pub use self::sequence::ImageSequence;
pub(crate) use self::sequence::Pattern;
pub use self::silence_threshold::{InvalidSilenceThreshold, SilenceThreshold};
pub use self::still::{STILL_SECONDS, is_still_container};
pub use self::stream::{ColorInfo, ColorRange, Stream};
pub use self::thumbnail_format::ThumbnailFormat;

mod audio_spec;
mod digest;
mod error;
pub(crate) mod fingerprint;
mod scene_threshold;
mod sequence;
mod silence_threshold;
mod still;
mod stream;
mod thumbnail_format;

/// Description d'un média sondé.
///
/// [`MediaInfo::new`] refuse ce que le moteur ne saurait jouer ; les champs
/// restent publics, comme ceux du domaine ([`svarog_timeline::MediaRef`]).
/// La relecture depuis un fichier ne repasse pas par [`MediaInfo::new`] :
/// l'index qui la porte a été écrit par une sonde qui l'avait acceptée.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MediaInfo {
    /// Nom du conteneur : `mp4`, `matroska`, `wav`…
    pub container: String,
    /// Durée totale du média ; c'est elle qui borne la source d'un clip
    /// ([`svarog_timeline::MediaRef::duration`]).
    pub duration: Timecode,
    /// Flux dans l'ordre du conteneur.
    pub streams: Vec<Stream>,
    /// La suite d'images que ce média est, quand il en est une (SV-433) :
    /// ce qu'il faut redonner à ffmpeg à chaque ouverture. Absente d'un
    /// fichier, et des index écrits avant elle.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub sequence: Option<ImageSequence>,
}

impl MediaInfo {
    /// Description d'un média que le moteur sait jouer.
    ///
    /// `path` ne sert qu'à nommer le refus : la description ne le garde pas,
    /// un média déplacé reste le même média.
    ///
    /// # Errors
    ///
    /// [`Error::Unsupported`] sans flux vidéo ni audio, ou si un flux vidéo
    /// n'a pas de dimensions, ou si un flux audio n'a pas de canal ou pas de
    /// fréquence d'échantillonnage.
    pub fn new(
        path: &Path,
        container: String,
        duration: Timecode,
        streams: Vec<Stream>,
    ) -> Result<Self, Error> {
        let playable = streams
            .iter()
            .any(|stream| matches!(stream, Stream::Video { .. } | Stream::Audio { .. }));
        let reason = if playable {
            streams.iter().find_map(Stream::defect)
        } else {
            Some("ni vidéo ni audio".to_owned())
        };
        match reason {
            Some(reason) => Err(Error::Unsupported {
                path: path.to_path_buf(),
                reason,
            }),
            None => Ok(Self {
                container,
                duration,
                streams,
                sequence: None,
            }),
        }
    }

    /// Lignes du premier flux vidéo — celui que la timeline lit et que
    /// `-map 0:v:0` décode — ; `None` sans image. C'est sur elles qu'un
    /// proxy se décide (`service/policy.rs`, `proxy.rs`) : les lignes, pas
    /// les colonnes, une source verticale de 540 × 960 n'en a pas trop.
    #[must_use]
    pub fn video_height(&self) -> Option<u32> {
        self.streams.iter().find_map(|stream| match stream {
            Stream::Video { height, .. } => Some(*height),
            Stream::Audio { .. } | Stream::Subtitle { .. } => None,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::error::Error as StdError;
    use svarog_timeline::FrameRate;

    type TestResult = Result<(), Box<dyn StdError>>;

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

    fn audio(sample_rate: u32, channels: u8) -> Stream {
        Stream::Audio {
            codec: "aac".to_owned(),
            sample_rate,
            channels,
            layout: Some("stereo".to_owned()),
            language: None,
        }
    }

    fn subtitle() -> Stream {
        Stream::Subtitle {
            codec: "subrip".to_owned(),
            language: Some("fra".to_owned()),
        }
    }

    /// Média de 90 s en `clip.mp4`.
    fn describe(streams: Vec<Stream>) -> Result<MediaInfo, Box<dyn StdError>> {
        let duration = Timecode::new(90, 1)?;
        let info = MediaInfo::new(
            Path::new("clip.mp4"),
            "mov,mp4".to_owned(),
            duration,
            streams,
        )?;
        Ok(info)
    }

    /// Message du refus ; une description acceptée se lit dans l'assertion.
    fn refusal(streams: Vec<Stream>) -> String {
        describe(streams).map_or_else(
            |error| error.to_string(),
            |info| format!("accepté : {info:?}"),
        )
    }

    #[test]
    fn new_keeps_container_duration_and_streams_in_order() -> TestResult {
        let info = describe(vec![video(1920, 1080), audio(48_000, 2), subtitle()])?;
        assert_eq!(info.container, "mov,mp4");
        assert_eq!(info.duration, Timecode::new(180, 2)?);
        assert_eq!(
            info.streams,
            [video(1920, 1080), audio(48_000, 2), subtitle()]
        );
        Ok(())
    }

    #[test]
    fn new_accepts_a_single_video_or_a_single_audio_stream() -> TestResult {
        assert_eq!(describe(vec![video(320, 240)])?.streams.len(), 1);
        assert_eq!(describe(vec![audio(44_100, 1)])?.streams.len(), 1);
        Ok(())
    }

    #[test]
    fn the_video_height_is_that_of_the_first_video_stream_and_none_without_image() -> TestResult {
        assert_eq!(
            describe(vec![audio(48_000, 2), video(3840, 2160)])?.video_height(),
            Some(2160)
        );
        assert_eq!(
            describe(vec![video(1280, 720), video(3840, 2160)])?.video_height(),
            Some(720),
            "le premier flux, pas le plus grand"
        );
        assert_eq!(describe(vec![audio(48_000, 2)])?.video_height(), None);
        Ok(())
    }

    #[test]
    fn new_refuses_a_media_without_video_nor_audio() {
        let expected = "média clip.mp4 non pris en charge : ni vidéo ni audio";
        assert_eq!(refusal(vec![]), expected);
        assert_eq!(refusal(vec![subtitle()]), expected, "des sous-titres seuls");
    }

    #[test]
    fn new_refuses_a_video_stream_without_dimensions() {
        assert_eq!(
            refusal(vec![audio(48_000, 2), video(0, 1080)]),
            "média clip.mp4 non pris en charge : flux vidéo h264 : résolution nulle 0x1080"
        );
        assert_eq!(
            refusal(vec![video(1920, 0)]),
            "média clip.mp4 non pris en charge : flux vidéo h264 : résolution nulle 1920x0"
        );
    }

    #[test]
    fn new_refuses_an_audio_stream_without_channels_or_sample_rate() {
        assert_eq!(
            refusal(vec![video(1920, 1080), audio(48_000, 0)]),
            "média clip.mp4 non pris en charge : flux audio aac sans canal"
        );
        assert_eq!(
            refusal(vec![audio(0, 2)]),
            "média clip.mp4 non pris en charge : flux audio aac sans fréquence d'échantillonnage"
        );
    }

    #[test]
    fn json_names_each_stream_by_its_variant_and_round_trips() -> TestResult {
        let colored = Stream::Video {
            codec: "hevc".to_owned(),
            width: 3840,
            height: 2160,
            frame_rate: FrameRate::FPS_23_976,
            pixel_format: "yuv420p10le".to_owned(),
            color: Some(ColorInfo {
                primaries: Some("bt2020".to_owned()),
                transfer: None,
                matrix: Some("bt2020nc".to_owned()),
                range: Some(ColorRange::Limited),
            }),
        };
        let info = describe(vec![colored, audio(48_000, 2), subtitle()])?;
        let json = serde_json::to_string(&info)?;
        assert_eq!(
            json,
            concat!(
                r#"{"container":"mov,mp4","duration":"90/1","streams":["#,
                r#"{"Video":{"codec":"hevc","width":3840,"height":2160,"frame_rate":"24000/1001","#,
                r#""pixel_format":"yuv420p10le","color":{"primaries":"bt2020","transfer":null,"#,
                r#""matrix":"bt2020nc","range":"Limited"}}},"#,
                r#"{"Audio":{"codec":"aac","sample_rate":48000,"channels":2,"layout":"stereo","#,
                r#""language":null}},"#,
                r#"{"Subtitle":{"codec":"subrip","language":"fra"}}]}"#
            )
        );
        assert_eq!(serde_json::from_str::<MediaInfo>(&json)?, info);
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field_on_the_description_and_on_a_stream() {
        let refused = serde_json::from_str::<MediaInfo>(
            r#"{"container":"wav","duration":"10/1","streams":[],"path":"a.wav"}"#,
        );
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `path`")),
            "le chemin appartient à l'index, pas à la description"
        );
        let refused = serde_json::from_str::<Stream>(
            r#"{"Subtitle":{"codec":"subrip","language":null,"title":"VF"}}"#,
        );
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `title`")),
            "un champ inconnu d'un flux n'est pas ignoré en silence"
        );
    }
}
