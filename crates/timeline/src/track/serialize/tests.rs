//! La forme écrite d'une piste, relue à l'identique.

use std::error::Error as StdError;

use crate::ids::IdGen;
use crate::level::Level;
use crate::track::tests::{layer_at, text_track, tiled};
use crate::transition::TransitionKind;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Message de refus du JSON, ou le JSON lui-même s'il passe.
fn refused(json: &str) -> String {
    match serde_json::from_str::<Track>(json) {
        Ok(_) => format!("{json} accepté"),
        Err(error) => error.to_string(),
    }
}

#[test]
fn json_lists_clips_by_position_keys_transitions_by_cut_and_round_trips() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, _) = tiled(&mut ids, &[(1, 1), (0, 1)])?;
    track.muted = true;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    track.set_transition(Timecode::new(1, 1)?, fade)?;
    let json = serde_json::to_string(&track)?;
    assert_eq!(
        json,
        concat!(
            r#"{"id":0,"kind":"Video","name":"V1","muted":true,"locked":false,"clips":["#,
            r#"{"id":3,"media":4,"source":{"start":"0/1","duration":"1/1"},"position":"0/1","speed":"1/1","enabled":true},"#,
            r#"{"id":1,"media":2,"source":{"start":"0/1","duration":"1/1"},"position":"1/1","speed":"1/1","enabled":true}],"#,
            r#""transitions":{"1/1":{"kind":"CrossFade","duration":"1/2"}},"layers":[]}"#
        ),
        "les clips sont triés par position, pas par ordre de pose"
    );
    let read: Track = serde_json::from_str(&json)?;
    assert_eq!(read, track);
    assert_eq!(serde_json::to_string(&read)?, json, "réécrit à l'identique");
    read.check_invariants()?;
    Ok(())
}

/// La mutation qu'il tue : le volume perdu au fichier, ou écrit sur
/// une piste qui n'en a pas changé.
#[test]
fn a_volume_round_trips_and_is_not_written_at_unity() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, _) = tiled(&mut ids, &[(0, 1)])?;
    assert!(!serde_json::to_string(&track)?.contains("volume"));
    track.volume = Volume::new(35)?;
    let json = serde_json::to_string(&track)?;
    assert!(json.contains(r#""volume":35"#), "{json}");
    assert_eq!(serde_json::from_str::<Track>(&json)?, track);
    Ok(())
}

/// La mutation qu'il tue : le solo ou le panoramique perdus au fichier,
/// ou écrits sur une piste qui n'y a pas touché (SV-413).
#[test]
fn the_mix_round_trips_and_is_not_written_when_neutral() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, _) = tiled(&mut ids, &[(0, 1)])?;
    let plain = serde_json::to_string(&track)?;
    for field in ["solo", "pan", "duck", "effects", "synthetic", "guide"] {
        assert!(!plain.contains(field), "{field} : {plain}");
    }
    track.solo = true;
    track.pan = Pan::new(-60)?;
    let under: TrackId = ids.fresh()?;
    track.duck = Some(Duck {
        under,
        depth: Level::new(9)?,
    });
    track.synthetic = true;
    let json = serde_json::to_string(&track)?;
    assert!(
        json.contains(r#""solo":true,"pan":-60,"duck":{"under":"#),
        "{json}"
    );
    assert!(json.contains(r#""synthetic":true"#), "{json}");
    assert_eq!(serde_json::from_str::<Track>(&json)?, track);
    Ok(())
}

#[test]
fn a_text_track_round_trips_with_its_layers_sorted() -> TestResult {
    let mut ids = IdGen::new();
    let mut track = text_track(&mut ids)?;
    track.locked = true;
    let late = layer_at(&mut ids, 4, 1)?;
    let early = layer_at(&mut ids, 0, 2)?;
    track.add_layer(late.clone())?;
    track.add_layer(early.clone())?;
    let json = serde_json::to_string(&track)?;
    let first = json
        .find(r#""start":"0/1""#)
        .ok_or("premier calque absent")?;
    let second = json
        .find(r#""start":"4/1""#)
        .ok_or("second calque absent")?;
    assert!(
        first < second,
        "triés par début, pas par ordre de pose : {json}"
    );
    let read: Track = serde_json::from_str(&json)?;
    assert_eq!(read, track);
    assert_eq!(read.layers().collect::<Vec<_>>(), [&early, &late]);
    Ok(())
}

/// JSON d'une piste vidéo de deux clips d'une seconde, `[0, 1)` et
/// `[1, 2)`, avec un fondu d'une demi-seconde sur leur coupe. Visible
/// de la piste : la lecture sans règles (`unvalidated`) forge le même
/// JSON.
pub(in crate::track) fn two_clips_and_a_fade(ids: &mut IdGen) -> Result<String, Box<dyn StdError>> {
    let (mut track, _) = tiled(ids, &[(0, 1), (1, 1)])?;
    let fade = Transition {
        kind: TransitionKind::DipToBlack,
        duration: Timecode::new(1, 2)?,
    };
    track.set_transition(Timecode::new(1, 1)?, fade)?;
    Ok(serde_json::to_string(&track)?)
}

#[test]
fn json_refuses_what_the_clip_and_layer_rules_refuse() -> TestResult {
    let mut ids = IdGen::new();
    let json = two_clips_and_a_fade(&mut ids)?;
    let overlapping = json.replace(r#""position":"1/1""#, r#""position":"1/2""#);
    assert_eq!(
        refused(&overlapping),
        "piste TrackId(0) : les clips ClipId(1) et ClipId(3) se chevauchent"
    );
    let frozen = json.replace(
        r#""speed":"1/1","enabled":true},{"#,
        r#""speed":"0/1","enabled":true},{"#,
    );
    assert_eq!(refused(&frozen), "vitesse nulle");
    let layered = json.replace(
        r#""layers":[]"#,
        &format!(
            r#""layers":[{}]"#,
            serde_json::to_string(&layer_at(&mut ids, 0, 1)?)?
        ),
    );
    assert_eq!(
        refused(&layered),
        "piste TrackId(0) de nature Video : Text attendue"
    );
    let unknown = json.replace(r#""locked":false"#, r#""locked":false,"armed":true"#);
    assert!(refused(&unknown).starts_with("unknown field `armed`"));
    Ok(())
}

#[test]
fn json_refuses_a_transition_off_a_cut_or_longer_than_its_clips() -> TestResult {
    let json = two_clips_and_a_fade(&mut IdGen::new())?;
    let off_cut = json.replace(r#""transitions":{"1/1""#, r#""transitions":{"1/2""#);
    assert_eq!(
        refused(&off_cut),
        "piste TrackId(0) : aucune coupe en 1/2 s"
    );
    let too_long = json.replace(r#""duration":"1/2"}}"#, r#""duration":"2/1"}}"#);
    assert_eq!(
        refused(&too_long),
        "transition en 1/1 s : durée au plus 1/1 s"
    );
    let empty = json.replace(r#""duration":"1/2"}}"#, r#""duration":"0/1"}}"#);
    assert_eq!(refused(&empty), "intervalle vide : durée 0/1 s");
    Ok(())
}

/// La mutation qu'il tue : le guide perdu au fichier (SV-485), ou un
/// projet d'avant le guide qui ne se relirait plus.
#[test]
fn a_guide_round_trips_and_a_project_written_before_it_reads_without_one() -> TestResult {
    let old = concat!(
        r#"{"id":0,"kind":"Audio","name":"Son","muted":false,"locked":false,"#,
        r#""clips":[],"transitions":{},"layers":[]}"#
    );
    let mut track: Track = serde_json::from_str(old)?;
    assert!(!track.guide, "sans le champ, pas de guide");
    track.guide = true;
    let json = serde_json::to_string(&track)?;
    assert!(json.contains(r#""guide":true"#), "{json}");
    assert_eq!(serde_json::from_str::<Track>(&json)?, track);
    Ok(())
}
