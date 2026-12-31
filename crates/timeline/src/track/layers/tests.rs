use crate::ids::{IdGen, LayerId};
use crate::track::tests::{layer_at, layer_on, text_track, track};

use super::*;

type TestResult = Result<(), Error>;

#[test]
fn add_layer_indexes_by_start_and_reads_back_sorted() -> TestResult {
    let mut ids = IdGen::new();
    let mut track = text_track(&mut ids)?;
    let late = layer_at(&mut ids, 5, 1)?;
    let early = layer_at(&mut ids, 0, 1)?;
    track.add_layer(late.clone())?;
    track.add_layer(early.clone())?;
    let seen: Vec<&TextLayer> = track.layers().collect();
    assert_eq!(seen, [&early, &late]);
    assert!(track.clips().is_empty(), "les clips ne bougent pas");
    track.check_invariants()
}

#[test]
fn add_layer_accepts_adjacent_layers() -> TestResult {
    let mut ids = IdGen::new();
    let mut track = text_track(&mut ids)?;
    track.add_layer(layer_at(&mut ids, 1, 1)?)?;
    track.add_layer(layer_at(&mut ids, 0, 1)?)?;
    track.add_layer(layer_at(&mut ids, 2, 1)?)?;
    assert_eq!(track.layers().count(), 3);
    track.check_invariants()
}

#[test]
fn add_layer_refuses_a_track_of_another_kind() -> TestResult {
    let mut ids = IdGen::new();
    let mut video = track(&mut ids)?;
    let layer = layer_at(&mut ids, 0, 1)?;
    let refused = video.add_layer(layer);
    assert_eq!(
        refused,
        Err(Error::WrongTrackKind {
            track: video.id(),
            kind: TrackKind::Video,
            expected: TrackKind::Text,
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("piste TrackId(0) de nature Video : Text attendue".to_owned())
    );
    assert_eq!(video.layers().count(), 0, "rien n'est écrit sur refus");
    for kind in [TrackKind::Audio, TrackKind::Subtitle] {
        let mut other = Track::new(ids.fresh()?, kind, "X");
        assert!(
            other.add_layer(layer_at(&mut ids, 0, 1)?).is_err(),
            "{kind:?}"
        );
    }
    Ok(())
}

#[test]
fn add_layer_refuses_an_overlap_on_either_side() -> TestResult {
    let mut ids = IdGen::new();
    let mut track = text_track(&mut ids)?;
    let placed = layer_at(&mut ids, 1, 2)?;
    track.add_layer(placed.clone())?;
    let track_id = track.id();
    let overlap = |b: LayerId| {
        Error::from(LayerError::LayerOverlap {
            track: track_id,
            a: placed.id,
            b,
        })
    };
    let straddling_start = layer_at(&mut ids, 0, 2)?;
    assert_eq!(
        track.add_layer(straddling_start.clone()),
        Err(overlap(straddling_start.id))
    );
    let inside = layer_at(&mut ids, 2, 1)?;
    let refused = track.add_layer(inside.clone());
    assert_eq!(refused, Err(overlap(inside.id)));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("piste TrackId(0) : les calques LayerId(1) et LayerId(3) se chevauchent".to_owned())
    );
    let same_start = layer_at(&mut ids, 1, 1)?;
    assert_eq!(
        track.add_layer(same_start.clone()),
        Err(overlap(same_start.id))
    );
    assert_eq!(track.layers().count(), 1, "rien n'est écrit sur refus");
    track.check_invariants()
}

/// `[start, end)` en secondes entières.
fn span(start: i64, end: i64) -> Result<TimeRange, Error> {
    TimeRange::between(Timecode::new(start, 1)?, Timecode::new(end, 1)?)
}

/// Une piste de titres et trois calques d'une seconde, en 0, 2 et 4 s.
fn three_titles(ids: &mut IdGen) -> Result<(Track, [TextLayer; 3]), Error> {
    let mut track = text_track(ids)?;
    let titles = [
        layer_at(ids, 0, 1)?,
        layer_at(ids, 2, 1)?,
        layer_at(ids, 4, 1)?,
    ];
    for title in &titles {
        track.add_layer(title.clone())?;
    }
    Ok((track, titles))
}

/// `layer` sous le même identifiant, sur `range`.
fn moved(layer: &TextLayer, range: TimeRange) -> TextLayer {
    let mut moved = layer.clone();
    moved.range = range;
    moved
}

#[test]
fn replace_layer_refuses_an_overlap_on_either_side_and_writes_nothing() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, [first, middle, last]) = three_titles(&mut ids)?;
    let before = track.clone();
    let refused = track.replace_layer(moved(&middle, span(0, 3)?));
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("piste TrackId(0) : les calques LayerId(1) et LayerId(2) se chevauchent".to_owned()),
        "le voisin d'avant"
    );
    assert_eq!(
        track.replace_layer(moved(&middle, span(2, 5)?)),
        Err(Error::from(LayerError::LayerOverlap {
            track: track.id(),
            a: last.id,
            b: middle.id,
        })),
        "le voisin d'après"
    );
    assert_eq!(
        track.replace_layer(moved(&first, span(2, 4)?)),
        Err(Error::from(LayerError::LayerOverlap {
            track: track.id(),
            a: middle.id,
            b: first.id,
        })),
        "par-dessus un autre, loin de sa place"
    );
    assert_eq!(track, before, "rien n'est écrit sur refus");
    Ok(())
}

#[test]
fn replace_layer_accepts_a_range_over_its_own() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, [_, middle, _]) = three_titles(&mut ids)?;
    track.replace_layer(moved(&middle, span(1, 4)?))?;
    track.replace_layer(moved(&middle, span(2, 3)?))?;
    let spans: Vec<TimeRange> = track.layers().map(|layer| layer.range).collect();
    assert_eq!(spans, [span(0, 1)?, span(2, 3)?, span(4, 5)?]);
    track.check_invariants()
}

#[test]
fn replace_layer_reindexes_under_the_new_start() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, [first, middle, last]) = three_titles(&mut ids)?;
    track.replace_layer(moved(&first, span(6, 7)?))?;
    let order: Vec<LayerId> = track.layers().map(|layer| layer.id).collect();
    assert_eq!(order, [middle.id, last.id, first.id]);
    let keys: Vec<Timecode> = track.layers.keys().copied().collect();
    assert_eq!(
        keys,
        [
            Timecode::new(2, 1)?,
            Timecode::new(4, 1)?,
            Timecode::new(6, 1)?
        ]
    );
    track.check_invariants()
}

#[test]
fn replace_layer_on_the_same_start_keeps_one_layer_under_that_key() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, [_, middle, _]) = three_titles(&mut ids)?;
    let mut renamed = moved(&middle, span(2, 4)?);
    renamed.set_content("Titre revu")?;
    track.replace_layer(renamed)?;
    let contents: Vec<&str> = track.layers().map(TextLayer::content).collect();
    assert_eq!(contents, ["Bonjour", "Titre revu", "Bonjour"]);
    assert_eq!(
        track.layers().nth(1).map(|layer| layer.range),
        Some(span(2, 4)?)
    );
    track.check_invariants()
}

#[test]
fn replace_layer_refuses_an_unknown_layer_and_a_track_of_another_kind() -> TestResult {
    let mut ids = IdGen::new();
    let (mut titles, _) = three_titles(&mut ids)?;
    let stranger = layer_on(ids.fresh()?, span(8, 9)?)?;
    let refused = titles.replace_layer(stranger.clone());
    assert_eq!(
        refused,
        Err(Error::from(LayerError::UnknownLayer { layer: stranger.id }))
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("calque LayerId(4) inconnu".to_owned())
    );
    assert_eq!(titles.layers().count(), 3, "rien n'est écrit sur refus");
    let mut video = track(&mut ids)?;
    assert_eq!(
        video.replace_layer(stranger),
        Err(Error::WrongTrackKind {
            track: video.id(),
            kind: TrackKind::Video,
            expected: TrackKind::Text,
        })
    );
    Ok(())
}

#[test]
fn remove_layer_gives_it_back_once_and_nothing_for_an_unknown_one() -> TestResult {
    let mut ids = IdGen::new();
    let (mut track, [first, middle, last]) = three_titles(&mut ids)?;
    assert_eq!(track.remove_layer(middle.id), Some(middle.clone()));
    let left: Vec<LayerId> = track.layers().map(|layer| layer.id).collect();
    assert_eq!(left, [first.id, last.id]);
    assert_eq!(track.remove_layer(middle.id), None, "déjà retiré");
    let unknown: LayerId = ids.fresh()?;
    assert_eq!(track.remove_layer(unknown), None);
    assert_eq!(track.layers().count(), 2);
    track.check_invariants()
}
