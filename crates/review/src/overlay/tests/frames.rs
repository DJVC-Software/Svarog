//! Ce que chaque image de la lecture pose (SV-470) : les calques sous la
//! tête de lecture, le texte qu'on tape, et rien de ce que le serveur
//! garde dans son image.

use std::sync::Arc;

use svarog_render::FontIndex;
use svarog_timeline::{Animation, AnimationKind, TextLayer, TimeRange, Timecode};

use super::super::{Overlay, Shown, drawn_at};
use super::canvas::{Built, fonts, montage, style};
use crate::domain::{ItemId, Scene};

/// La scène d'une seconde portant « Titre », animé de `entrance` en
/// entrée, et l'identifiant du calque.
fn titled(entrance: Option<AnimationKind>) -> Built<(Scene, ItemId)> {
    let range = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut layer = TextLayer::new(fresh()?, range, "Titre", style(64))?;
    if let Some(kind) = entrance {
        layer.motion.entrance = Some(Animation::new(kind, Timecode::new(1, 5)?)?);
    }
    let scene = crate::player::fixture::scene_of(&montage(layer)?)?;
    let mut blocks = scene.lanes().iter().flat_map(|lane| lane.layers.items());
    let block = blocks.next();
    let id = block.ok_or("aucun calque")?.id.clone();
    Ok((scene, id))
}

/// Un identifiant que `montage` remplace.
fn fresh() -> Built<svarog_timeline::LayerId> {
    Ok(serde_json::from_value(serde_json::Value::from(0_u64))?)
}

/// Les largeurs des titres posés à `at`, sans ceux de `skipped`, le texte
/// `draft` tapé.
fn widths(fonts: Arc<FontIndex>, shown: &Shown<'_>) -> Vec<usize> {
    let mut overlay = Overlay::new(fonts);
    let drawn = drawn_at(&mut overlay, shown);
    drawn.iter().map(|title| title.sprite.size[0]).collect()
}

fn half() -> Built<Timecode> {
    Ok(Timecode::new(1, 2)?)
}

#[test]
fn a_typed_letter_shows_in_the_next_frame_without_any_render() -> Built<()> {
    let Some(fonts) = fonts()? else {
        return Ok(());
    };
    let (scene, id) = titled(None)?;
    let mut shown = Shown {
        scene: &scene,
        at: half()?,
        skipped: &[],
        draft: None,
    };
    let before = widths(Arc::clone(&fonts), &shown);
    shown.draft = Some((&id, "Titres"));
    let after = widths(fonts, &shown);
    assert_eq!((before.len(), after.len()), (1, 1));
    assert!(after[0] > before[0], "{after:?} après {before:?}");
    Ok(())
}

#[test]
fn a_layer_outside_the_playhead_is_not_drawn() -> Built<()> {
    let Some(fonts) = fonts()? else {
        return Ok(());
    };
    let (scene, _) = titled(None)?;
    let shown = Shown {
        scene: &scene,
        at: Timecode::new(1, 1)?,
        skipped: &[],
        draft: None,
    };
    assert_eq!(widths(fonts, &shown), Vec::<usize>::new());
    Ok(())
}

#[test]
fn a_layer_the_server_keeps_in_its_picture_is_not_drawn_twice() -> Built<()> {
    let Some(fonts) = fonts()? else {
        return Ok(());
    };
    let (scene, id) = titled(None)?;
    let skipped = [id.0];
    let shown = Shown {
        scene: &scene,
        at: half()?,
        skipped: &skipped,
        draft: None,
    };
    assert_eq!(widths(fonts, &shown), Vec::<usize>::new());
    Ok(())
}

#[test]
fn a_typewriter_layer_is_left_to_the_server() -> Built<()> {
    let Some(fonts) = fonts()? else {
        return Ok(());
    };
    let (scene, _) = titled(Some(AnimationKind::Typewriter))?;
    let shown = Shown {
        scene: &scene,
        at: half()?,
        skipped: &[],
        draft: None,
    };
    assert_eq!(widths(fonts, &shown), Vec::<usize>::new());
    Ok(())
}

#[test]
fn a_popping_layer_is_drawn_with_its_gesture_of_the_instant() -> Built<()> {
    let Some(fonts) = fonts()? else {
        return Ok(());
    };
    let (scene, _) = titled(Some(AnimationKind::Pop))?;
    let shown = Shown {
        scene: &scene,
        at: Timecode::new(1, 25)?,
        skipped: &[],
        draft: None,
    };
    let mut overlay = Overlay::new(fonts);
    let drawn = drawn_at(&mut overlay, &shown);
    let moment = drawn.first().ok_or("aucun titre")?.moment;
    assert!(moment.scale > 1.0, "un pop commence grand : {moment:?}");
    Ok(())
}
