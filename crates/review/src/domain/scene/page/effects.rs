//! L'objet `effects` d'un clip, tel que `timeline_inspect` l'écrit
//! (SV-414, SV-446) : les effets du son et ceux de l'image dans un même
//! objet, comme `set_clip { effects }` les reçoit. La fenêtre les range à
//! part : le son avec le volume, l'image avec la couleur. L'incrustation
//! et le masque (SV-447) s'écrivent à côté, sous `key` et `mask`, et
//! rejoignent l'image.

use serde::{Deserialize, Deserializer, de};
use serde_json::{Map, Value};
use svarog_timeline::{ClipEffects, Mask, VideoEffects};

/// Les membres que portent les effets du son ; les autres sont ceux de
/// l'image.
const SOUND: [&str; 6] = ["low", "mid", "high", "compress", "denoise", "clear_voice"];

/// Les effets d'un clip, absents s'ils sont neutres.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub(super) struct Effects {
    pub(super) sound: ClipEffects,
    pub(super) picture: VideoEffects,
}

impl<'de> Deserialize<'de> for Effects {
    fn deserialize<D: Deserializer<'de>>(given: D) -> Result<Self, D::Error> {
        let written = Map::deserialize(given)?;
        let (sound, mut picture): (Map<String, Value>, Map<String, Value>) = written
            .into_iter()
            .partition(|(name, _)| SOUND.contains(&name.as_str()));
        // Chaque image clé est doublée de son `at_display` (ADR 0007) :
        // le domaine ne lit que `at`.
        for member in picture.values_mut() {
            undisplayed(member);
            if let Some(strength) = member.get_mut("strength") {
                undisplayed(strength);
            }
        }
        Ok(Self {
            sound: serde_json::from_value(Value::Object(sound)).map_err(de::Error::custom)?,
            picture: serde_json::from_value(Value::Object(picture)).map_err(de::Error::custom)?,
        })
    }
}

/// Le masque que `timeline_inspect` écrit hors d'`effects` (SV-447), ses
/// mesures sans leurs `at_display`.
///
/// # Errors
///
/// Ce que la lecture d'un [`Mask`] refuse.
pub(super) fn masked<'de, D: Deserializer<'de>>(given: D) -> Result<Option<Mask>, D::Error> {
    let Some(mut written) = Option::<Map<String, Value>>::deserialize(given)? else {
        return Ok(None);
    };
    written.values_mut().for_each(undisplayed);
    serde_json::from_value(Value::Object(written)).map_err(de::Error::custom)
}

/// `member` sans les `at_display` de ses images clés.
fn undisplayed(member: &mut Value) {
    let keys = member.get_mut("keys").and_then(Value::as_array_mut);
    for key in keys.into_iter().flatten().filter_map(Value::as_object_mut) {
        key.remove("at_display");
    }
}

#[cfg(test)]
mod tests {
    use serde_json::json;
    use svarog_timeline::Timecode;

    use super::Effects;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn sound_and_picture_members_are_read_apart() -> TestResult {
        let read: Effects = serde_json::from_value(json!({
            "low": 6,
            "grain": 20,
            "blur": { "keys": [
                { "at": "0/1", "at_display": "00:00:00.000", "value": 0 },
                { "at": "2/1", "at_display": "00:00:02.000", "value": 100 },
            ] },
            "lut": { "path": "/looks/a.cube", "strength": 40 },
        }))?;
        assert_eq!(read.sound.low.value(), 6);
        assert_eq!(read.picture.blur.at(Timecode::new(1, 1)?)?.value(), 50);
        assert_eq!(
            read.picture.lut.map(|lut| lut.path),
            Some("/looks/a.cube".to_owned())
        );
        Ok(())
    }
}
