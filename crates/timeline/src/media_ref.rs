//! Ce que la timeline sait d'un média : une référence, pas un fichier.

use serde::{Deserialize, Serialize};

use crate::frame_rate::FrameRate;
use crate::ids::MediaId;
use crate::timecode::Timecode;

/// Média tel que la timeline le voit.
///
/// Le chemin, le conteneur, les codecs appartiennent à l'adaptateur `media`
/// (docs/INGENIERIE.md § 2.1) : il sonde le fichier et construit cette
/// référence, le domaine n'en lit que ce qui borne un clip et ce qui dit
/// sur quelle nature de piste il se joue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct MediaRef {
    /// Identifiant sous lequel les clips désignent ce média.
    pub id: MediaId,
    /// Durée totale : la source d'un clip s'arrête avant elle.
    pub duration: Timecode,
    /// Le média porte un flux vidéo.
    pub has_video: bool,
    /// Canaux du flux audio ; `0` pour un média muet.
    pub audio_channels: u8,
    /// Cadence du flux vidéo ; `None` sans image ou à cadence variable.
    pub frame_rate: Option<FrameRate>,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use crate::ids::IdGen;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn json_names_every_field_and_round_trips() -> TestResult {
        let mut ids = IdGen::new();
        let media = MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(90, 1)?,
            has_video: true,
            audio_channels: 2,
            frame_rate: Some(FrameRate::FPS_23_976),
        };
        let json = serde_json::to_string(&media)?;
        assert_eq!(
            json,
            concat!(
                r#"{"id":0,"duration":"90/1","has_video":true,"audio_channels":2,"#,
                r#""frame_rate":"24000/1001"}"#
            )
        );
        assert_eq!(serde_json::from_str::<MediaRef>(&json)?, media);
        let silent_still = MediaRef {
            audio_channels: 0,
            frame_rate: None,
            ..media
        };
        let json = serde_json::to_string(&silent_still)?;
        assert!(json.ends_with(r#""frame_rate":null}"#), "{json}");
        assert_eq!(serde_json::from_str::<MediaRef>(&json)?, silent_still);
        Ok(())
    }

    #[test]
    fn json_refuses_an_unknown_field() {
        let refused = serde_json::from_str::<MediaRef>(
            r#"{"id":0,"duration":"90/1","has_video":true,"audio_channels":2,"frame_rate":null,"path":"a.mp4"}"#,
        );
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `path`")),
            "le chemin appartient à l'adaptateur, pas au domaine"
        );
    }
}
