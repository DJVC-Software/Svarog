//! Coller plusieurs clips sur le serveur partagé (SV-404) : le collage de
//! deux clips part en un seul `timeline_edit`, un lot (SV-403), qu'un seul
//! COMMAND+Z défait. Chaque attendu vient de la session de l'agent.
//!
//! Le projet est celui de `montage.rs` : sur V1, plan1 de 0 à 3 s, plan2
//! de 3 à 6 s, plan3 de 6 à 9 s ; sur Voix, la voix de 1 à 11 s ; à 40
//! pixels par seconde depuis le repère de l'instant zéro de la règle.

use egui::{Key, Modifiers, pos2};
use egui_kittest::kittest::Queryable;

use super::hand::{press, release};
use super::patience::answered;
use super::shared_montage::{Read, clip, clips, joined};
use super::shared_title::ruler_zero;
use super::shown::Shown;
use super::{Bounded, Site, TestResult, montage};

/// Un clic sur le clip `label` de la timeline, `modifiers` tenus : le plus
/// bas des nœuds qui le nomment, la ligne de son média étant au-dessus.
fn pick(shown: &mut Shown, label: &str, modifiers: Modifiers) -> TestResult {
    {
        let nodes = shown.harness.query_all_by_label(label);
        let lowest = nodes.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
        lowest.ok_or(label)?.click_modifiers(modifiers);
    }
    shown.harness.step();
    Ok(())
}

/// La tête de lecture posée d'un clic dans la règle, `x` pixels après le
/// bord gauche du temps.
fn playhead_at(shown: &mut Shown, x: f32) -> TestResult {
    let zero = ruler_zero(shown)?;
    let tick = pos2(zero.left() + x, zero.center().y);
    press(shown, tick, &[]);
    release(shown, tick);
    Ok(())
}

/// COMMAND+`pressed`, puis la réponse de l'écriture qui part.
fn command(shown: &mut Shown, pressed: Key) -> TestResult {
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, pressed);
    shown.harness.step();
    answered(shown)
}

/// Les clips relus, triés pour se comparer sans dépendre de l'ordre des
/// pages.
fn sorted(mut read: Vec<Read>) -> Vec<Read> {
    read.sort();
    read
}

/// LE CRITÈRE, sur le vrai serveur : plan1 et la voix choisis, COMMAND+C,
/// la tête de lecture en 12 s, COMMAND+V : un seul `timeline_edit`, et
/// l'agent relit plan1 en 12 s sur V1 et la voix en 13 s sur Voix, l'écart
/// d'une seconde gardé. Un seul COMMAND+Z rend les quatre clips d'avant.
///
/// Les mutations qu'elle tue : le collage en deux appels, que deux pas
/// d'historique sépareraient et qu'un seul retour ne défait qu'à moitié ;
/// le lot écrit dans une forme que le serveur refuse.
#[test]
fn two_clips_pasted_are_undone_by_one_command_z() -> TestResult {
    let site = Site::new("partage-collage")?;
    if !montage::write(&site, "two_clips_pasted_are_undone_by_one")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let before = sorted(clips(&mut agent)?);
    pick(&mut shown, "plan1.mp4", Modifiers::NONE)?;
    pick(&mut shown, "voix.wav", Modifiers::SHIFT)?;
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::C);
    shown.harness.step();
    playhead_at(&mut shown, 480.0)?;
    command(&mut shown, Key::V)?;
    let mut pasted = before.clone();
    pasted.push(clip("V1", "12/1", "3/1", "1/1"));
    pasted.push(clip("Voix", "13/1", "10/1", "1/1"));
    assert_eq!(sorted(clips(&mut agent)?), sorted(pasted));
    assert_eq!(shared.received(&["timeline_edit"]), [1]);
    command(&mut shown, Key::Z)?;
    assert_eq!(sorted(clips(&mut agent)?), before);
    assert_eq!(shared.received(&["timeline_edit"]), [1]);
    Ok(())
}
