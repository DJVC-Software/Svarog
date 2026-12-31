//! Les titres ôtés de l'image d'une lecture (SV-470), sur le montage à
//! quatre pistes du domaine : « Titre » sur `[0, 2)`, « Tiers inférieur »
//! sur `[2, 5)`.

use std::error::Error as StdError;

use svarog_timeline::{
    Animation, AnimationKind, LayerId, TextLayer, TimeRange, Timeline, fixtures,
};

use super::super::print::tests::seconds;
use super::{Letters, picture};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'image de `timeline` aux titres dessinés par la fenêtre.
fn lettered(timeline: &Timeline) -> Result<Letters, Box<dyn StdError>> {
    picture(timeline, &serde_json::to_value(timeline)?, true)?.ok_or_else(|| "rien d'ôté".into())
}

/// Les calques de `timeline`, piste par piste.
fn layers(timeline: &Timeline) -> Vec<TextLayer> {
    let tracks = timeline.tracks().iter();
    tracks.flat_map(|track| track.layers().cloned()).collect()
}

/// Le premier calque de `timeline` changé par `change`.
fn retitled(
    timeline: &mut Timeline,
    change: impl FnOnce(&mut TextLayer) -> Result<(), Box<dyn StdError>>,
) -> Result<LayerId, Box<dyn StdError>> {
    let mut layer = layers(timeline).into_iter().next().ok_or("aucun calque")?;
    change(&mut layer)?;
    let id = layer.id;
    timeline.replace_layer(layer)?;
    Ok(id)
}

/// Tue : une image qui garde ses titres, qu'un mot tapé rendrait de nouveau.
#[test]
fn a_retyped_or_moved_title_leaves_the_picture_as_it_was() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let before = lettered(&timeline)?;
    assert!(layers(&before.timeline).is_empty());
    retitled(&mut timeline, |layer| {
        layer.set_content("Titre neuf")?;
        layer.range = TimeRange::new(seconds(1)?, seconds(1)?)?;
        Ok(())
    })?;
    let after = lettered(&timeline)?;
    assert_eq!(after.written, before.written);
    assert!(after.kept.is_empty());
    Ok(())
}

/// Tue : un titre supprimé, puis ajouté de nouveau, qui ferait rendre
/// l'image.
#[test]
fn a_deleted_or_added_title_leaves_the_picture_as_it_was() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let before = lettered(&timeline)?;
    let first = layers(&timeline).into_iter().next().ok_or("aucun calque")?;
    let track = timeline.layer(first.id).ok_or("calque absent")?.0.id();
    let lane = timeline.track_mut(track).ok_or("piste absente")?;
    lane.remove_layer(first.id).ok_or("calque absent")?;
    let deleted = lettered(&timeline)?;
    assert_eq!(deleted.written, before.written);
    timeline.add_layer(track, first)?;
    assert_eq!(lettered(&timeline)?.written, before.written);
    Ok(())
}

/// Tue : une machine à écrire ôtée, que la fenêtre ne dessine pas.
#[test]
fn a_typewriter_title_stays_in_the_picture_and_is_named() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let typed = retitled(&mut timeline, |layer| {
        let typing = Animation::new(AnimationKind::Typewriter, seconds(1)?)?;
        layer.motion.entrance = Some(typing);
        Ok(())
    })?;
    let letters = lettered(&timeline)?;
    assert_eq!(letters.kept, [typed]);
    let left: Vec<LayerId> = layers(&letters.timeline).iter().map(|it| it.id).collect();
    assert_eq!(left, [typed]);
    Ok(())
}

/// Tue : une image raccourcie à la fin de son dernier clip, qui couperait
/// le noir qu'un titre tardif prolonge.
#[test]
fn a_title_past_the_last_clip_keeps_the_length_of_the_picture() -> TestResult {
    let mut timeline = fixtures::multitrack()?;
    let end = timeline.duration();
    retitled(&mut timeline, |layer| {
        layer.range = TimeRange::new(end, seconds(3)?)?;
        Ok(())
    })?;
    let letters = lettered(&timeline)?;
    assert_eq!(letters.timeline.duration(), timeline.duration());
    let ghosts = layers(&letters.timeline);
    assert_eq!(ghosts.len(), 1);
    assert_eq!(ghosts[0].style.color.a, 0, "un calque qui ne se voit pas");
    Ok(())
}

/// Tue : une image privée de ses titres quand la fenêtre ne les dessine pas.
#[test]
fn without_live_text_the_picture_keeps_every_title() -> TestResult {
    let timeline = fixtures::multitrack()?;
    assert!(picture(&timeline, &serde_json::to_value(&timeline)?, false)?.is_none());
    Ok(())
}
