//! Le rapport sur la timeline de référence, forgée : chaque règle violée
//! dans son JSON, relu sans règles, est nommée — toutes, pas la première.

use std::error::Error as StdError;

use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::catalog::MediaCatalog;
use crate::ids::{AnyId, ClipId, LayerId, LinkGroupId, MarkerId, MediaId, RegionId, TrackId};
use crate::media_ref::MediaRef;
use crate::timecode::Timecode;
use crate::timeline::reference::reference;
use crate::timeline::serialize::Unvalidated;
use crate::timeline::{LinkGroup, Timeline};
use crate::violation::{Violation, ViolationKind};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'identifiant `raw`, de la famille attendue : celui que le JSON porte.
pub(in crate::timeline) fn id<T: DeserializeOwned>(raw: u64) -> Result<T, serde_json::Error> {
    serde_json::from_value(Value::from(raw))
}

/// Le JSON de la timeline de référence, retouché par `edit`.
fn forged_json(edit: impl FnOnce(&mut Value)) -> Result<Value, Box<dyn StdError>> {
    let (timeline, _) = reference()?;
    let mut json = serde_json::to_value(&timeline)?;
    edit(&mut json);
    Ok(json)
}

/// La timeline de référence, son JSON retouché par `edit` puis relu sans
/// règles.
pub(in crate::timeline) fn forged(
    edit: impl FnOnce(&mut Value),
) -> Result<Timeline, Box<dyn StdError>> {
    let unvalidated: Unvalidated = serde_json::from_value(forged_json(edit)?)?;
    Ok(Timeline::try_from(unvalidated)?)
}

/// Le clip ralenti de la référence, `[4, 6)`, avancé à `5/2` : il
/// chevauche le clip accéléré, `[2, 3)`.
pub(in crate::timeline) fn overlap(json: &mut Value) {
    // 12/5 s, la soixantième trame : un chevauchement, et rien d'autre.
    // Une position hors trame en ferait un second constat (SV-266).
    json["tracks"][0]["clips"][2]["position"] = json!("12/5");
}

/// Le catalogue où chaque média de `timeline` dure exactement ce que ses
/// clips en jouent.
fn catalog_fitting(timeline: &Timeline) -> MediaCatalog {
    let mut catalog = MediaCatalog::new();
    for clip in timeline
        .tracks()
        .iter()
        .flat_map(|track| track.clips().values())
    {
        let end = clip.source.end();
        let duration = catalog
            .get(clip.media)
            .map_or(end, |media| media.duration.max(end));
        catalog.insert(MediaRef {
            id: clip.media,
            duration,
            has_video: true,
            audio_channels: 0,
            frame_rate: None,
        });
    }
    catalog
}

#[test]
fn the_reference_timeline_violates_nothing_with_or_without_a_catalog() -> TestResult {
    let (timeline, _) = reference()?;
    assert_eq!(timeline.validate(), []);
    assert_eq!(timeline.validate_with(&catalog_fitting(&timeline)), []);
    let read = forged(|_| {})?;
    assert_eq!(
        read.tracks(),
        timeline.tracks(),
        "relue sans règles, la même"
    );
    assert_eq!(read.validate(), []);
    Ok(())
}

/// Le critère d'acceptation du ticket : un JSON forgé avec deux clips qui
/// se chevauchent produit exactement une violation, `Overlap`.
#[test]
fn a_forged_json_with_two_overlapping_clips_yields_exactly_one_overlap() -> TestResult {
    let json = forged_json(overlap)?;
    let refused = serde_json::from_value::<Timeline>(json.clone())
        .err()
        .map(|error| error.to_string());
    assert_eq!(
        refused.as_deref(),
        Some("piste TrackId(0) : les clips ClipId(3) et ClipId(5) se chevauchent"),
        "la lecture avec règles refuse toujours"
    );
    let unvalidated: Unvalidated = serde_json::from_value(json)?;
    let timeline = Timeline::try_from(unvalidated)?;
    assert_eq!(
        timeline.validate(),
        [Violation {
            track: Some(id::<TrackId>(0)?),
            clips: vec![id::<ClipId>(3)?, id::<ClipId>(5)?],
            kind: ViolationKind::Overlap,
        }]
    );
    assert!(timeline.check_invariants().is_err());
    Ok(())
}

/// Ce que la lecture sans règles refuse encore, parce que la structure ne
/// peut pas le porter et que `validate` ne le dirait donc jamais.
#[test]
fn unvalidated_still_refuses_an_identifier_carried_by_two_clips_or_two_tracks() {
    let refused = |edit: fn(&mut Value)| {
        forged(edit).map_or_else(|error| error.to_string(), |_| "accepté".to_owned())
    };
    assert_eq!(
        refused(|json| json["tracks"][1]["clips"][0]["id"] = json!(1)),
        "clip ClipId(1) déjà présent",
        "même sur une autre piste"
    );
    assert_eq!(
        refused(|json| json["tracks"][1]["id"] = json!(0)),
        "piste TrackId(0) déjà présente"
    );
    assert!(
        refused(|json| json["index"] = json!({})).starts_with("unknown field `index`"),
        "la même forme que la timeline, aucun champ de plus"
    );
}

#[test]
fn a_broken_link_names_the_absent_member_or_the_shared_track() -> TestResult {
    let absent = forged(|json| json["links"][0]["members"] = json!([3, 99]))?;
    let group: LinkGroupId = id(9)?;
    assert_eq!(
        absent.validate(),
        [Violation {
            track: None,
            clips: vec![id::<ClipId>(99)?],
            kind: ViolationKind::BrokenLink { group },
        }]
    );
    let same_track = forged(|json| json["links"][0]["members"] = json!([3, 5]))?;
    assert_eq!(
        same_track.validate(),
        [Violation {
            track: Some(id::<TrackId>(0)?),
            clips: vec![id::<ClipId>(3)?, id::<ClipId>(5)?],
            kind: ViolationKind::BrokenLink { group },
        }],
        "le clip accéléré et le clip ralenti sont tous deux sur la piste vidéo"
    );
    assert_eq!(
        same_track
            .link_groups()
            .map(LinkGroup::id)
            .collect::<Vec<_>>(),
        [group],
        "rapporté, le groupe est toujours là"
    );
    Ok(())
}

/// Ce qu'une violation `IdAboveGenerator` situe : la piste, les clips,
/// l'identifiant.
fn unserved(violation: Violation) -> Option<(Option<TrackId>, Vec<ClipId>, AnyId)> {
    match violation.kind {
        ViolationKind::IdAboveGenerator { id } => Some((violation.track, violation.clips, id)),
        _ => None,
    }
}

#[test]
fn an_identifier_the_generator_never_served_is_reported_where_it_is_carried() -> TestResult {
    // Le générateur s'arrête à 6 : tout ce qui est porté à partir du média
    // du clip ralenti, dans l'ordre de la forme écrite — un clip nommé
    // quand l'identifiant est le sien ou celui de son média.
    let timeline = forged(|json| json["ids"]["next"] = json!(6))?;
    let report: Vec<_> = timeline.validate().into_iter().map(unserved).collect();
    let (video, audio, text) = (id::<TrackId>(0)?, id::<TrackId>(7)?, id::<TrackId>(10)?);
    let (fast, slow, sound) = (id::<ClipId>(3)?, id::<ClipId>(5)?, id::<ClipId>(8)?);
    let expected = [
        (Some(video), vec![slow], AnyId::from(id::<MediaId>(6)?)),
        (Some(audio), Vec::new(), audio.into()),
        (Some(audio), vec![sound], sound.into()),
        (Some(text), Vec::new(), text.into()),
        (Some(text), Vec::new(), id::<LayerId>(11)?.into()),
        (None, Vec::new(), id::<MarkerId>(12)?.into()),
        (None, Vec::new(), id::<MarkerId>(13)?.into()),
        (None, Vec::new(), id::<RegionId>(14)?.into()),
        (None, Vec::new(), id::<RegionId>(15)?.into()),
        (None, vec![fast, sound], id::<LinkGroupId>(9)?.into()),
    ];
    assert_eq!(report, expected.map(Some));
    Ok(())
}

#[test]
fn a_catalog_bounds_each_source_by_its_media_and_an_unknown_media_bounds_nothing() -> TestResult {
    let (timeline, fast) = reference()?;
    let mut catalog = catalog_fitting(&timeline);
    // Le média du clip accéléré, et de son son, ramené à une seconde :
    // leur source `[1/2, 2)` dépasse désormais.
    let short = MediaRef {
        duration: Timecode::new(1, 1)?,
        ..*catalog.get(fast.media).ok_or("média absent du catalogue")?
    };
    catalog.insert(short);
    let out = |track: u64, clip: u64, media: MediaId| -> Result<Violation, serde_json::Error> {
        Ok(Violation {
            track: Some(id(track)?),
            clips: vec![id(clip)?],
            kind: ViolationKind::ClipOutOfMedia { media },
        })
    };
    assert_eq!(
        timeline.validate_with(&catalog),
        [out(0, 3, fast.media)?, out(7, 8, fast.media)?]
    );
    assert_eq!(
        timeline.validate(),
        [],
        "sans catalogue, la fin n'est pas jugée"
    );
    let first: MediaId = id(2)?;
    let mut partial = MediaCatalog::new();
    partial.insert(MediaRef { id: first, ..short });
    assert_eq!(
        timeline.validate_with(&partial),
        [out(0, 1, first)?],
        "un média que le catalogue ne donne pas ne borne rien"
    );
    Ok(())
}

#[test]
fn a_source_before_zero_is_reported_without_any_catalog() -> TestResult {
    let timeline = forged(|json| {
        json["tracks"][0]["clips"][0]["source"]["start"] = json!("-1/2");
    })?;
    assert_eq!(
        timeline.validate(),
        [Violation {
            track: Some(id::<TrackId>(0)?),
            clips: vec![id::<ClipId>(1)?],
            kind: ViolationKind::ClipOutOfMedia {
                media: id::<MediaId>(2)?,
            },
        }]
    );
    Ok(())
}

#[test]
fn layers_overlapping_or_carrying_the_same_identifier_are_both_reported() -> TestResult {
    // Sur la piste texte, un second calque `[2, 4)` sur le premier,
    // `[1, 3)` ; sur une piste texte de plus, le premier calque tel quel.
    let timeline = forged(|json| {
        let mut second = json["tracks"][2]["layers"][0].clone();
        second["id"] = json!(16);
        second["range"]["start"] = json!("2/1");
        let mut twin_track = json["tracks"][2].clone();
        twin_track["id"] = json!(17);
        if let Some(layers) = json["tracks"][2]["layers"].as_array_mut() {
            layers.push(second);
        }
        if let Some(tracks) = json["tracks"].as_array_mut() {
            tracks.push(twin_track);
        }
        json["ids"]["next"] = json!(18);
    })?;
    let layer: LayerId = id(11)?;
    assert_eq!(
        timeline.validate(),
        [
            Violation {
                track: Some(id::<TrackId>(10)?),
                clips: Vec::new(),
                kind: ViolationKind::LayerOverlap {
                    a: layer,
                    b: id::<LayerId>(16)?,
                },
            },
            Violation {
                track: Some(id::<TrackId>(17)?),
                clips: Vec::new(),
                kind: ViolationKind::DuplicateLayerId { id: layer },
            },
        ]
    );
    Ok(())
}
