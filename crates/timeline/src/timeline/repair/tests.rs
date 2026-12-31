//! La réparation de la timeline de référence, forgée : chaque écriture
//! est rapportée, le rapport d'après ne nomme plus que l'irréparable, et
//! un refus n'a rien écrit.

use std::error::Error as StdError;

use serde_json::json;

use crate::error::Error;
use crate::ids::{AnyId, ClipId, LinkGroupId, RegionId, TrackId};
use crate::range::TimeRange;
use crate::repair::Repair;
use crate::timecode::Timecode;
use crate::timeline::reference::reference;
use crate::timeline::validate::tests::{forged, id, overlap};
use crate::violation::ViolationKind;

type TestResult = Result<(), Box<dyn StdError>>;

#[test]
fn repair_of_the_reference_timeline_writes_nothing() -> TestResult {
    let (mut timeline, _) = reference()?;
    assert_eq!(timeline.repair()?, []);
    let (mut untouched, _) = reference()?;
    assert_eq!(timeline.tracks(), untouched.tracks());
    assert_eq!(
        timeline.link_groups().collect::<Vec<_>>(),
        untouched.link_groups().collect::<Vec<_>>()
    );
    assert_eq!(timeline.fresh::<ClipId>()?, untouched.fresh::<ClipId>()?);
    Ok(())
}

#[test]
fn repair_trims_the_overlapping_clip_at_its_head_and_the_index_follows() -> TestResult {
    let mut timeline = forged(overlap)?;
    let slow: ClipId = id(5)?;
    let three = Timecode::new(3, 1)?;
    assert_eq!(
        timeline.repair()?,
        [Repair::ClipTrimmed {
            track: id::<TrackId>(0)?,
            clip: slow,
            start: three,
        }]
    );
    assert_eq!(timeline.validate(), []);
    timeline.check_invariants()?;
    // `[12/5, 22/5)` à vitesse 1/2, rogné à 3 s : trois cinquièmes de
    // seconde de piste avancent la source de trois dixièmes.
    let trimmed = timeline
        .remove_clip(slow)
        .ok_or("clip introuvable par l'index")?;
    assert_eq!(trimmed.position, three);
    assert_eq!(
        trimmed.source,
        TimeRange::new(Timecode::new(3, 10)?, Timecode::new(7, 10)?)?
    );
    Ok(())
}

#[test]
fn repair_removes_a_covered_clip_which_leaves_its_group() -> TestResult {
    // Sur la piste audio, un clip `[0, 3)` posé sous le son `[2, 3)`, lié
    // à l'image.
    let mut timeline = forged(|json| {
        let cover = json!({
            "id": 16, "media": 4,
            "source": {"start": "0/1", "duration": "3/1"},
            "position": "0/1", "speed": "1/1", "enabled": true
        });
        if let Some(clips) = json["tracks"][1]["clips"].as_array_mut() {
            clips.push(cover);
        }
        json["ids"]["next"] = json!(17);
    })?;
    let sound: ClipId = id(8)?;
    assert_eq!(
        timeline.repair()?,
        [
            Repair::ClipRemoved {
                track: id::<TrackId>(7)?,
                clip: sound,
            },
            Repair::LinkDissolved {
                group: id::<LinkGroupId>(9)?,
            },
        ],
        "le groupe que le son laisse seul est dissous, et rapporté"
    );
    assert_eq!(timeline.validate(), []);
    timeline.check_invariants()?;
    assert_eq!(timeline.remove_clip(sound), None, "sorti de l'index");
    assert_eq!(
        timeline.link_groups().count(),
        0,
        "seule, l'image n'a plus rien à suivre"
    );
    Ok(())
}

#[test]
fn repair_dissolves_a_broken_group_once_whatever_it_violates() -> TestResult {
    let mut timeline = forged(|json| json["links"][0]["members"] = json!([3, 5, 99]))?;
    let group: LinkGroupId = id(9)?;
    assert_eq!(
        timeline.validate().len(),
        2,
        "un membre absent, deux sur la piste vidéo"
    );
    assert_eq!(timeline.repair()?, [Repair::LinkDissolved { group }]);
    assert_eq!(timeline.link_groups().count(), 0);
    assert_eq!(timeline.validate(), []);
    timeline.check_invariants()?;
    Ok(())
}

#[test]
fn repair_raises_the_generator_past_every_identifier_it_never_served() -> TestResult {
    let mut timeline = forged(|json| json["ids"]["next"] = json!(14))?;
    let raised = |raw: u64| -> Result<Repair, serde_json::Error> {
        Ok(Repair::GeneratorRaised {
            past: id::<RegionId>(raw)?.into(),
        })
    };
    assert_eq!(timeline.repair()?, [raised(14)?, raised(15)?]);
    assert_eq!(timeline.validate(), []);
    assert_eq!(
        timeline.fresh::<ClipId>()?,
        id::<ClipId>(16)?,
        "le prochain identifiant est au-delà de tout ce qui est porté"
    );
    Ok(())
}

#[test]
fn repair_past_the_last_identifier_is_reported_once_and_exhausts_the_generator() -> TestResult {
    let mut timeline = forged(|json| json["tracks"][2]["id"] = json!(u64::MAX))?;
    let past: AnyId = id::<TrackId>(u64::MAX)?.into();
    assert_eq!(timeline.repair()?, [Repair::GeneratorRaised { past }]);
    assert_eq!(timeline.validate(), [], "plus rien à resservir");
    assert_eq!(timeline.repair()?, [], "et plus rien à relever");
    assert_eq!(timeline.fresh::<ClipId>(), Err(Error::IdsExhausted));
    Ok(())
}

#[test]
fn repair_removes_a_transition_without_a_cut_and_shortens_a_long_one() -> TestResult {
    let mut timeline = forged(|json| {
        let transitions = &mut json["tracks"][0]["transitions"];
        transitions["2/1"]["duration"] = json!("3/1");
        transitions["1/1"] = json!({"kind": "CrossFade", "duration": "1/2"});
    })?;
    let video: TrackId = id(0)?;
    assert_eq!(
        timeline.repair()?,
        [
            Repair::TransitionRemoved {
                track: video,
                at: Timecode::new(1, 1)?,
            },
            Repair::TransitionShortened {
                track: video,
                at: Timecode::new(2, 1)?,
                duration: Timecode::new(1, 1)?,
            },
        ]
    );
    assert_eq!(timeline.validate(), []);
    timeline.check_invariants()?;
    Ok(())
}

#[test]
fn repair_reports_tracks_then_links_then_the_generator() -> TestResult {
    let mut timeline = forged(|json| {
        overlap(json);
        json["links"][0]["members"] = json!([3, 99]);
        json["ids"]["next"] = json!(15);
    })?;
    let kinds: Vec<_> = timeline
        .validate()
        .into_iter()
        .map(|violation| violation.kind)
        .collect();
    assert!(matches!(
        kinds[..],
        [
            ViolationKind::Overlap,
            ViolationKind::BrokenLink { .. },
            ViolationKind::IdAboveGenerator { .. }
        ]
    ));
    let done = timeline.repair()?;
    assert!(matches!(
        done[..],
        [
            Repair::ClipTrimmed { .. },
            Repair::LinkDissolved { .. },
            Repair::GeneratorRaised { .. }
        ]
    ));
    assert_eq!(timeline.validate(), []);
    timeline.check_invariants()?;
    Ok(())
}

#[test]
fn repair_leaves_overlapping_layers_for_the_report() -> TestResult {
    let mut timeline = forged(|json| {
        let mut second = json["tracks"][2]["layers"][0].clone();
        second["id"] = json!(16);
        second["range"]["start"] = json!("2/1");
        if let Some(layers) = json["tracks"][2]["layers"].as_array_mut() {
            layers.push(second);
        }
        json["ids"]["next"] = json!(17);
    })?;
    let before = timeline.validate();
    assert!(
        matches!(before[..], [ref only] if matches!(only.kind, ViolationKind::LayerOverlap { .. }))
    );
    assert_eq!(timeline.repair()?, []);
    assert_eq!(timeline.validate(), before, "le rapport est le même après");
    Ok(())
}

#[test]
fn a_trim_that_overflows_refuses_and_writes_nothing() -> TestResult {
    // Un clip `[1, 3)` sur le premier de la piste vidéo, `[0, 2)`, dont la
    // source commence à l'avant-dernier instant représentable : le rogner
    // d'une seconde à vitesse 1/2 avance la source d'une demi-seconde, hors
    // de l'étendue de `Timecode`.
    let forge = |json: &mut serde_json::Value| {
        let far = json!({
            "id": 16, "media": 2,
            "source": {"start": "9223372036854775806/1", "duration": "1/1"},
            "position": "1/1", "speed": "1/2", "enabled": true
        });
        if let Some(clips) = json["tracks"][0]["clips"].as_array_mut() {
            clips.push(far);
        }
        json["ids"]["next"] = json!(17);
    };
    let mut timeline = forged(forge)?;
    let untouched = forged(forge)?;
    assert!(matches!(timeline.repair(), Err(Error::Overflow { .. })));
    assert_eq!(timeline.tracks(), untouched.tracks());
    assert_eq!(timeline.validate(), untouched.validate());
    Ok(())
}
