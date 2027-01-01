//! La base d'un `Timecode` ne traverse l'OTIO que dans un sens, et cette
//! épreuve le **documente** au lieu de le laisser découvrir en production.
//!
//! `Timecode::new` réduit par PGCD, `Timecode::rescale` ne réduit pas, et le
//! `PartialEq` du domaine compare en produits croisés : deux écritures d'un
//! même instant sont égales pour le montage et différentes sur le papier.
//! L'export ramène tout sur la grille (`otio/time.rs`), et l'import ne peut
//! donc pas restituer la base d'où l'instant venait.
//!
//! D'où l'obstacle 2 de SV-117 : comparer `serde_json::to_value(&timeline)`
//! après un aller-retour est **plus strict que le domaine** et tombe sur un
//! montage légal. C'est ce que cette épreuve fixe, dans les deux sens : le
//! montage est égal, le texte du domaine ne l'est pas, et le ré-export OTIO
//! l'est au caractère.

use std::num::NonZeroU32;

use serde_json::json;
use svarog_timeline::{Clip, FrameRate, Ratio, TimeRange, TimelineSettings};

use super::*;

/// Un montage d'un seul clip de 2 s posé à 2 s, sa position écrite sur la base
/// de 48 kHz au lieu de la fraction réduite que `Timecode::new` rend.
fn rescaled() -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let tile = Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?,
        position: Timecode::new(2, 1)?.rescale(base)?,
        speed: Ratio::default(),
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    timeline.add_clip(video, tile)?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Un instant écrit sur une autre base revient **égal** au montage, et ne
/// revient pas écrit pareil : les deux formes sont dans l'épreuve, recopiées à
/// la main.
///
/// **Et c'est le seul champ qui diffère** : l'épreuve le montre au lieu de
/// l'affirmer — la forme écrite du départ, ce seul `position` remis à `"2/1"`,
/// est **égale** à celle du montage relu. Un second écart ferait tomber cette
/// dernière égalité.
///
/// Tombe sur : un critère d'acceptation écrit en comparaison de
/// `serde_json::to_value(&timeline)` — il tomberait sur ce montage-ci, qui est
/// légal —, et sur un ré-export qui ne serait plus identique.
#[test]
fn a_rescaled_position_comes_back_equal_but_not_written_the_same() -> TestResult {
    let source = project(rescaled()?);
    let text = exported(&source)?;
    let mut resolver = Resolutions::default();
    let report = back(&text, &mut resolver)?;
    assert_eq!(report.project.timeline.tracks(), source.timeline.tracks());
    assert_eq!(report.dropped, Vec::new());
    assert_eq!(exported(&report.project)?, text);
    let mut before = serde_json::to_value(&source.timeline)?;
    let after = serde_json::to_value(&report.project.timeline)?;
    assert_ne!(after, before);
    assert_eq!(
        before["tracks"][0]["clips"][0]["position"],
        json!("96000/48000")
    );
    assert_eq!(after["tracks"][0]["clips"][0]["position"], json!("2/1"));
    before["tracks"][0]["clips"][0]["position"] = json!("2/1");
    assert_eq!(after, before);
    Ok(())
}

/// Le volume, les fondus (SV-391), le panoramique (SV-413) et les effets
/// (SV-414) d'un clip, le solo, le panoramique et le ducking de sa piste,
/// qu'OTIO ne nomme pas, traversent par la métadonnée et reviennent tels
/// quels.
///
/// Tombe sur : le son oublié à l'export, ou relu aux valeurs par défaut.
#[test]
fn a_clip_volume_and_fades_come_back_through_the_metadata() -> TestResult {
    let mut source = rescaled()?;
    let track = source.tracks().first().ok_or("aucune piste")?.id();
    let placed = source.tracks()[0]
        .clips()
        .values()
        .next()
        .ok_or("aucun clip")?
        .id;
    let mut clip = source.remove_clip(placed).ok_or("clip absent")?;
    clip.volume = svarog_timeline::Volume::new(50)?;
    clip.fade_in = Timecode::new(1, 2)?;
    clip.fade_out = Timecode::new(1, 4)?;
    clip.pan = svarog_timeline::Pan::new(-35)?;
    clip.effects.low = svarog_timeline::Level::new(6)?;
    clip.effects.denoise = svarog_timeline::Level::new(40)?;
    clip.effects.clear_voice = true;
    source.add_clip(track, clip)?;
    let under = source.tracks().last().ok_or("aucune piste")?.id();
    let mixed = source.track_mut(track).ok_or("piste absente")?;
    mixed.solo = true;
    mixed.pan = svarog_timeline::Pan::new(80)?;
    let depth = svarog_timeline::Level::new(9)?;
    mixed.duck = Some(svarog_timeline::Duck { under, depth });
    let source = project(source);
    let mut resolver = Resolutions::default();
    let report = back(&exported(&source)?, &mut resolver)?;
    assert_eq!(report.project.timeline.tracks(), source.timeline.tracks());
    assert_eq!(report.dropped, Vec::new());
    Ok(())
}

/// La transformation et la couleur de l'image d'un clip (SV-396, SV-397),
/// qu'OTIO ne nomme pas, traversent par la métadonnée et reviennent telles
/// quelles, images clés comprises.
///
/// Des effets d'image : un flou, une LUT, une incrustation et un masque
/// inversé.
fn looked() -> Result<svarog_timeline::VideoEffects, Box<dyn std::error::Error>> {
    Ok(svarog_timeline::VideoEffects {
        blur: svarog_timeline::Animated::Fixed(svarog_timeline::Level::new(30)?),
        lut: Some(svarog_timeline::Lut::full("/looks/a.cube".to_owned())),
        key: Some(svarog_timeline::Key::of("#00ff00".parse()?)),
        mask: Some(svarog_timeline::Mask {
            invert: true,
            ..svarog_timeline::Mask::centered(svarog_timeline::Shape::Ellipse)
        }),
        ..svarog_timeline::VideoEffects::NEUTRAL
    })
}

/// Tombe sur : l'une ou l'autre oubliée à l'export, ou relue neutre.
#[test]
fn a_clip_transform_comes_back_through_the_metadata() -> TestResult {
    let mut source = rescaled()?;
    let track = source.tracks().first().ok_or("aucune piste")?.id();
    let placed = source.tracks()[0]
        .clips()
        .values()
        .next()
        .ok_or("aucun clip")?
        .id;
    let mut clip = source.remove_clip(placed).ok_or("clip absent")?;
    clip.transform.y = svarog_timeline::Animated::Fixed(svarog_timeline::Level::new(-200)?);
    clip.transform.crop_right = svarog_timeline::Animated::Fixed(svarog_timeline::Level::new(25)?);
    // Une rotation animée (SV-422) : ses images clés passent aussi.
    let key = |at, value, ease| -> Result<_, Box<dyn std::error::Error>> {
        Ok(svarog_timeline::Keyframe {
            at: svarog_timeline::Timecode::new(at, 4)?,
            value: svarog_timeline::Level::new(value)?,
            ease,
        })
    };
    let keys = vec![
        key(0, 0, svarog_timeline::Ease::Ease)?,
        key(3, 45, svarog_timeline::Ease::Linear)?,
    ];
    clip.transform.rotation = svarog_timeline::Animated::Keyed {
        keys: svarog_timeline::Keys::new(keys)?,
    };
    clip.color.saturation = svarog_timeline::Level::new(140)?;
    // Des effets d'image (SV-446, SV-447) : ils passent aussi.
    clip.video_effects = looked()?;
    // Des mouvements de caméra (SV-431) : ils passent aussi.
    clip.motion.punch.push(svarog_timeline::Punch {
        at: svarog_timeline::Timecode::new(1, 2)?,
        strength: svarog_timeline::Level::new(14)?,
    });
    source.add_clip(track, clip)?;
    let source = project(source);
    let mut resolver = Resolutions::default();
    let report = back(&exported(&source)?, &mut resolver)?;
    assert_eq!(report.project.timeline.tracks(), source.timeline.tracks());
    assert_eq!(report.dropped, Vec::new());
    Ok(())
}

/// Les effets d'extension d'un clip (SV-510), qu'OTIO ne nomme pas,
/// traversent par la métadonnée, par leur nom et leurs valeurs, sans que
/// l'extension soit là.
///
/// Tombe sur : la liste oubliée à l'export, ou relue vide.
#[test]
fn a_clip_extension_effect_comes_back_by_its_name() -> TestResult {
    let mut source = rescaled()?;
    let track = source.tracks().first().ok_or("aucune piste")?.id();
    let first = source.tracks()[0].clips().values().next();
    let placed = first.ok_or("aucun clip")?.id;
    let mut clip = source.remove_clip(placed).ok_or("clip absent")?;
    let grain = json!({ "extension": "retro", "effect": "grain", "values": { "amount": 40 } });
    clip.extension_effects.push(serde_json::from_value(grain)?);
    source.add_clip(track, clip)?;
    let source = project(source);
    let report = back(&exported(&source)?, &mut Resolutions::default())?;
    assert_eq!(report.project.timeline.tracks(), source.timeline.tracks());
    assert_eq!(report.dropped, Vec::new());
    Ok(())
}

/// La stabilisation d'un clip (SV-522), qu'OTIO ne nomme pas, traverse
/// par la métadonnée ; son analyse reste au cache du projet.
///
/// Tombe sur : le réglage oublié à l'export, ou relu éteint.
#[test]
fn a_clip_stabilization_comes_back_through_the_metadata() -> TestResult {
    let mut source = rescaled()?;
    let track = source.tracks().first().ok_or("aucune piste")?.id();
    let first = source.tracks()[0].clips().values().next();
    let placed = first.ok_or("aucun clip")?.id;
    let mut clip = source.remove_clip(placed).ok_or("clip absent")?;
    let steady = json!({ "enabled": true, "shakiness": 7, "edges": "keep" });
    clip.stabilization = serde_json::from_value(steady)?;
    source.add_clip(track, clip)?;
    let source = project(source);
    let report = back(&exported(&source)?, &mut Resolutions::default())?;
    assert_eq!(report.project.timeline.tracks(), source.timeline.tracks());
    assert_eq!(report.dropped, Vec::new());
    Ok(())
}
