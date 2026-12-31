//! Le slip et le slide à la souris (SV-482), sur la scène de
//! `rolling.rs` : chaque plan lit [1/2, 7/2) d'un média de 4 s.

use super::*;

use crate::domain::{Gesture, Glide};

/// Le glissement que rend le relâchement : son clip, sa forme, son écart.
fn glide(op: Option<Op>) -> Option<(ItemId, Glide, Timecode)> {
    match op? {
        Op::Glide {
            clip, glide, delta, ..
        } => Some((clip, glide, delta)),
        _ => None,
    }
}

/// LE CRITÈRE : Alt+glisser plan3 de 12 pixels en glisse le contenu de
/// 7/24 s, d'un seul `slip` ; l'aperçu le laisse en place.
///
/// La mutation qu'elle tue, dans `grip/glide.rs` : l'écart brut, ou le
/// clip déplacé dans l'aperçu.
#[test]
fn alt_dragging_a_clip_slips_its_content() -> TestResult {
    let scene = scene(|_| {})?;
    let grip = dragged(&scene, Hold::Glide(clip("8"), Glide::Slip), 12, "4");
    assert_eq!(shown(&grip), Some(vec![plan3()?]));
    let glance = grip.readout().ok_or("pas de bulle")?;
    assert_eq!((glance.gesture, glance.frames), (Gesture::Slip, 7));
    let expected = (clip("8"), Glide::Slip, at(7, 24)?);
    assert_eq!(glide(released(grip)), Some(expected));
    Ok(())
}

/// LE CRITÈRE : un slip d'une seconde vers le début s'arrête au début du
/// média, une demi-seconde avant ; la voix, qui lit tout son média, ne
/// glisse pas du tout, et le relâchement n'envoie rien.
///
/// La mutation qu'elle tue, dans `grip/room.rs` : la source jamais bornée.
#[test]
fn a_slip_stops_at_the_ends_of_the_media() -> TestResult {
    let scene = scene(|_| {})?;
    let grip = dragged(&scene, Hold::Glide(clip("8"), Glide::Slip), -40, "4");
    assert_eq!(grip.readout().map(|glance| glance.stopped), Some(true));
    let expected = (clip("8"), Glide::Slip, at(-1, 2)?);
    assert_eq!(glide(released(grip)), Some(expected));
    let voice = dragged(&scene, Hold::Glide(clip("9"), Glide::Slip), 12, "5");
    assert_eq!(voice.readout().map(|glance| glance.frames), Some(0));
    assert_eq!(released(voice), None);
    Ok(())
}

/// LE CRITÈRE : Alt+Maj+glisser plan2 de 12 pixels le fait coulisser de
/// 7/24 s, d'un seul `slide` ; l'aperçu le montre décalé, plan1 allongé et
/// plan3 raccourci d'autant.
///
/// La mutation qu'elle tue, dans `grip/glide.rs` : les voisins oubliés de
/// l'aperçu, ou le slide écrit en slip.
#[test]
fn alt_shift_dragging_a_clip_slides_it_between_its_neighbours() -> TestResult {
    let scene = scene(|_| {})?;
    let grip = dragged(&scene, Hold::Glide(clip("7"), Glide::Slide), 12, "4");
    let moved = placed("4", "7", at(79, 24)?, at(151, 24)?)?;
    let before = placed("4", "6", Timecode::ZERO, at(79, 24)?)?;
    let after = placed("4", "8", at(151, 24)?, at(9, 1)?)?;
    assert_eq!(shown(&grip), Some(vec![moved, before, after]));
    let expected = (clip("7"), Glide::Slide, at(7, 24)?);
    assert_eq!(glide(released(grip)), Some(expected));
    Ok(())
}

/// Plan1 n'a pas de voisin avant lui : l'appui ne le prend pas pour un
/// slide, que le serveur refuserait ; un slip, si.
///
/// La mutation qu'elle tue, dans `grip/glide.rs` : le voisin manquant
/// jamais lu.
#[test]
fn a_clip_without_two_neighbours_does_not_slide() -> TestResult {
    let scene = scene(|_| {})?;
    assert!(!Grip::takes(&scene, Hold::Glide(clip("6"), Glide::Slide)));
    assert!(Grip::takes(&scene, Hold::Glide(clip("6"), Glide::Slip)));
    Ok(())
}
