//! Le ducking et la normalisation d'un clip (SV-414), sur la scène du
//! projet de test : V1 (piste 4) et Voix (piste 5), plan2 (clip 7, média
//! 1, source [0,5 s ; 3,5 s)).

use serde_json::json;

use crate::domain::Ducking;

use super::*;

/// Une piste baisse sous une autre, pas sous elle-même, et la même baisse
/// reposée n'écrit rien : le serveur refuserait la première, n'écrirait
/// rien de la seconde.
#[test]
fn a_track_ducks_under_another_but_not_under_itself() -> TestResult {
    let ducked = |under: &str| Ducking {
        under: TrackId(under.to_owned()),
        depth: 12,
    };
    let v1 = TrackId("4".to_owned());
    let plain = scene(|_| {})?;
    let wanted = Edit::duck(&plain, &v1, Some(ducked("5"))).map(|edit| edit.op);
    let expected = Op::Duck {
        track: v1.clone(),
        duck: Some(ducked("5")),
    };
    assert_eq!(wanted, Some(expected));
    assert_eq!(Edit::duck(&plain, &v1, Some(ducked("4"))), None);
    let held = scene(|reply| reply["tracks"][0]["duck"] = json!({ "under": "5", "depth": 12 }))?;
    assert_eq!(Edit::duck(&held, &v1, Some(ducked("5"))), None);
    Ok(())
}

/// Normaliser nomme le média et la source du clip, ce que la mesure lit.
#[test]
fn normalizing_a_clip_names_its_media_and_source() -> TestResult {
    let scene = scene(|_| {})?;
    let plan2 = ItemId("7".to_owned());
    let wanted = Edit::normalize(&scene, &plan2, -14).map(|edit| edit.op);
    let source = TimeRange::new(Timecode::new(1, 2)?, Timecode::new(3, 1)?)?;
    let expected = Op::Normalize {
        clip: plan2,
        media: "1".to_owned(),
        source,
        target: -14,
    };
    assert_eq!(wanted, Some(expected));
    Ok(())
}
