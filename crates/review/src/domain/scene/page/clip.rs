//! Un clip de la page, tel que `timeline_inspect` l'écrit : sa piste,
//! son média, l'intervalle qu'il occupe, son groupe de liens, sa vitesse
//! son son et la transformation de son image.

use serde::{Deserialize, Deserializer, de};
use serde_json::Value;
use svarog_timeline::{
    ColorGrade, Error, ExtensionEffect, Key, Mask, Motion, Ratio, Stabilization, TimeRange,
    Timecode, Transform, VideoEffects,
};

use super::Bounds;
use super::effects::{Effects, masked};
use crate::domain::scene::item::{ItemId, LinkId, Sound, TrackId};

/// Un clip, sa piste, son média, l'intervalle qu'il occupe, et son groupe
/// de liens.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "ClipWire")]
pub(in crate::domain::scene) struct ClipEntry {
    pub(in crate::domain::scene) id: ItemId,
    pub(in crate::domain::scene) track_id: TrackId,
    pub(in crate::domain::scene) media_id: String,
    pub(in crate::domain::scene) span: TimeRange,
    pub(in crate::domain::scene) link: Option<LinkId>,
    /// La part de son média qu'il joue.
    pub(in crate::domain::scene) source: TimeRange,
    pub(in crate::domain::scene) speed: Ratio,
    /// Son volume et ses fondus (SV-391).
    pub(in crate::domain::scene) sound: Sound,
    /// La transformation de son image (SV-396).
    pub(in crate::domain::scene) transform: Transform,
    /// Sa correction de couleur (SV-397).
    pub(in crate::domain::scene) color: ColorGrade,
    /// Ses mouvements de caméra (SV-431).
    pub(in crate::domain::scene) motion: Motion,
    /// Les effets de son image (SV-446).
    pub(in crate::domain::scene) video_effects: VideoEffects,
    /// Lu à l'envers, figé (SV-428).
    pub(in crate::domain::scene) reverse: bool,
    pub(in crate::domain::scene) freeze: bool,
    /// Ses effets d'extension (SV-510).
    pub(in crate::domain::scene) extension_effects: Vec<ExtensionEffect>,
    /// Sa stabilisation (SV-522).
    pub(in crate::domain::scene) stabilization: Stabilization,
    /// Actif (SV-469).
    pub(in crate::domain::scene) enabled: bool,
}

#[derive(Deserialize)]
struct ClipWire {
    id: ItemId,
    track_id: TrackId,
    media_id: String,
    position: Timecode,
    /// La durée sur la piste, vitesse comprise : pas celle de la source.
    duration: Timecode,
    /// Nul hors groupe : le serveur écrit `null`, pas une chaîne vide.
    link_group_id: Option<LinkId>,
    /// Un intervalle rendu, lu par ses deux bornes comme un autre : sa
    /// durée est celle du média, vitesse non comprise.
    source: Bounds,
    speed: Ratio,
    /// Absents d'un serveur d'avant SV-391 : 100 % sans fondu.
    #[serde(flatten)]
    sound: Sound,
    /// Absente d'un serveur d'avant SV-396 : l'image neutre.
    #[serde(default, deserialize_with = "displayed")]
    transform: Transform,
    /// Absente d'un serveur d'avant SV-397, ou neutre : la couleur telle
    /// quelle.
    #[serde(default)]
    color: ColorGrade,
    /// Absents d'un serveur d'avant SV-431, ou immobile : aucun.
    #[serde(default, deserialize_with = "moved")]
    motion: Motion,
    /// Les effets du son et de l'image (SV-414, SV-446), lus ici plutôt
    /// que par `sound`, qui n'en garde que le son ; absents s'ils sont
    /// neutres.
    #[serde(default)]
    effects: Effects,
    /// L'incrustation et le masque (SV-447), absents s'il n'y en a pas.
    #[serde(default)]
    key: Option<Key>,
    #[serde(default, deserialize_with = "masked")]
    mask: Option<Mask>,
    /// Absents à l'endroit, non figé, et d'un serveur d'avant SV-428.
    #[serde(default)]
    reverse: bool,
    #[serde(default)]
    freeze: bool,
    /// Absents sans effet d'extension, et d'un serveur d'avant SV-510.
    #[serde(default)]
    extension_effects: Vec<ExtensionEffect>,
    /// Absente éteinte, et d'un serveur d'avant SV-522.
    #[serde(default)]
    stabilization: Stabilization,
    /// Absent d'un serveur qui ne l'écrivait pas : actif.
    #[serde(default = "active")]
    enabled: bool,
}

/// Un clip dont la page ne dit pas l'état : actif, comme le domaine le
/// crée.
const fn active() -> bool {
    true
}

impl TryFrom<ClipWire> for ClipEntry {
    type Error = Error;

    fn try_from(wire: ClipWire) -> Result<Self, Error> {
        Ok(Self {
            span: TimeRange::new(wire.position, wire.duration)?,
            source: TimeRange::new(wire.source.start, wire.source.duration)?,
            id: wire.id,
            track_id: wire.track_id,
            media_id: wire.media_id,
            link: wire.link_group_id,
            speed: wire.speed,
            sound: Sound {
                effects: wire.effects.sound,
                ..wire.sound
            },
            transform: wire.transform,
            color: wire.color,
            motion: wire.motion,
            video_effects: VideoEffects {
                key: wire.key,
                mask: wire.mask,
                ..wire.effects.picture
            },
            reverse: wire.reverse,
            freeze: wire.freeze,
            extension_effects: wire.extension_effects,
            stabilization: wire.stabilization,
            enabled: wire.enabled,
        })
    }
}

/// La transformation que `timeline_inspect` écrit, chaque image clé
/// doublée de son `at_display` (ADR 0007, SV-422) : le domaine ne lit pas
/// ce double, qui ne dit rien de plus que `at`.
fn displayed<'de, D: Deserializer<'de>>(given: D) -> Result<Transform, D::Error> {
    let mut written = Value::deserialize(given)?;
    if let Some(members) = written.as_object_mut() {
        let keys = members
            .values_mut()
            .filter_map(|member| member.get_mut("keys")?.as_array_mut());
        for key in keys.flatten() {
            if let Some(key) = key.as_object_mut() {
                key.remove("at_display");
            }
        }
    }
    serde_json::from_value(written).map_err(de::Error::custom)
}

/// Les mouvements que `timeline_inspect` écrit, chaque instant et chaque
/// durée doublés de leur affichage (SV-431) : le domaine ne lit que
/// l'instant.
fn moved<'de, D: Deserializer<'de>>(given: D) -> Result<Motion, D::Error> {
    let mut written = Value::deserialize(given)?;
    for name in ["punch", "shake"] {
        let events = written.get_mut(name).and_then(Value::as_array_mut);
        for event in events
            .into_iter()
            .flatten()
            .filter_map(Value::as_object_mut)
        {
            event.retain(|key, _| !key.ends_with("_display"));
        }
    }
    if let Some(pulse) = written.get_mut("pulse").and_then(Value::as_object_mut) {
        pulse.remove("at_display");
    }
    serde_json::from_value(written).map_err(de::Error::custom)
}

#[cfg(test)]
mod tests {
    use serde_json::{Value, json};
    use svarog_timeline::Timecode;

    use super::ClipEntry;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Un clip tel qu'un serveur d'avant SV-391 l'écrit.
    fn before() -> Value {
        json!({
            "id": "7", "track_id": "4", "media_id": "1",
            "position": "3/1", "duration": "3/1", "link_group_id": null,
            "source": { "start": "0/1", "duration": "3/1" }, "speed": "1/1",
        })
    }

    #[test]
    fn a_clip_from_a_server_before_its_sound_reads_at_unity_without_fades() -> TestResult {
        let clip: ClipEntry = serde_json::from_value(before())?;
        assert_eq!(clip.sound.volume, 100);
        assert!(clip.transform.is_identity(), "d'avant SV-396 : neutre");
        assert!(clip.color.is_neutral(), "d'avant SV-397, ou tue : neutre");
        assert_eq!(
            (clip.sound.fade_in, clip.sound.fade_out),
            (Timecode::ZERO, Timecode::ZERO)
        );
        Ok(())
    }

    #[test]
    fn a_clip_reads_its_transform_whole() -> TestResult {
        let mut written = before();
        written["transform"] = json!({ "x": -12, "opacity": 40, "crop_top": 5 });
        let clip: ClipEntry = serde_json::from_value(written)?;
        let read = clip.transform;
        let pose = read.pose().ok_or("fixe")?;
        let values = [pose.x.value(), pose.opacity.value(), pose.crop_top.value()];
        assert_eq!(values, [-12, 40, 5]);
        assert_eq!(pose.scale.value(), 100);
        Ok(())
    }

    #[test]
    fn a_clip_reads_its_keys_past_their_displayed_instant() -> TestResult {
        let mut written = before();
        written["transform"] = json!({ "opacity": { "keys": [
            { "at": "0/1", "at_display": "00:00:00.000", "value": 0, "ease": "linear" },
            { "at": "2/1", "at_display": "00:00:02.000", "value": 100, "ease": "ease" },
        ] } });
        let read = serde_json::from_value::<ClipEntry>(written)?.transform;
        assert_eq!(read.opacity.keys().len(), 2);
        assert_eq!(read.at(Timecode::new(1, 1)?)?.opacity.value(), 50);
        Ok(())
    }

    #[test]
    fn a_clip_reads_its_motion_past_its_displayed_instants() -> TestResult {
        let mut written = before();
        written["motion"] = json!({
            "shake": [{ "at": "1/1", "at_display": "00:00:01.000", "duration": "1/2",
                        "duration_display": "00:00:00.500", "strength": 40 }],
            "pulse": { "strength": 4, "at": ["2/1"], "at_display": ["00:00:02.000"] },
        });
        let read = serde_json::from_value::<ClipEntry>(written)?.motion;
        assert_eq!(
            read.shake.first().map(|shake| shake.duration),
            Some(Timecode::new(1, 2)?)
        );
        assert_eq!(
            read.pulse.map(|pulse| pulse.at),
            Some(vec![Timecode::new(2, 1)?])
        );
        assert!(read.punch.is_empty());
        Ok(())
    }

    #[test]
    fn a_clip_reads_its_color_whole() -> TestResult {
        let mut written = before();
        written["color"] = json!({ "saturation": 0, "temperature": 3200 });
        let read = serde_json::from_value::<ClipEntry>(written)?.color;
        assert_eq!(
            [read.saturation.value(), read.temperature.value()],
            [0, 3200]
        );
        assert_eq!(read.contrast.value(), 100);
        Ok(())
    }

    #[test]
    fn a_clip_reads_its_volume_and_fades() -> TestResult {
        let mut written = before();
        written["volume"] = json!(35);
        written["fade_in"] = json!("1/2");
        written["fade_out"] = json!("1/4");
        let clip: ClipEntry = serde_json::from_value(written)?;
        assert_eq!(clip.sound.volume, 35);
        assert_eq!(clip.sound.fade_in, Timecode::new(1, 2)?);
        assert_eq!(clip.sound.fade_out, Timecode::new(1, 4)?);
        Ok(())
    }
}
