//! La molette sur l'inspecteur le fait défiler et ne règle rien (SV-544) :
//! un curseur croisé ou survolé garde la valeur du clip, rien ne part au
//! serveur, et un curseur qui n'est plus tenu montre la valeur du clip.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! (clip 7), à 100 % ; dans `extending.rs`, il porte le grain de Rétro,
//! sa force à 25 %, son défaut.

#![expect(clippy::float_cmp, reason = "un curseur montre des pas entiers")]

use egui::accesskit::Role;
use egui::{Event, Id, Modifiers, MouseWheelUnit, Pos2, TouchPhase, vec2};
use egui_kittest::kittest::{NodeT, Queryable};

use super::extending::{both, chosen, retro};
use super::framing::{self, dial};
use super::mouse::{edits, press};
use super::{Shown, TestResult};

/// Des images de 1/64 s : 80 font plus d'une seconde, plus que tout délai
/// qu'un réglage attendrait avant d'écrire.
const SECOND: usize = 80;

/// Le curseur `label` : sa place et la valeur qu'il montre.
fn slider(shown: &Shown, label: &str) -> Result<(Pos2, f64), String> {
    let node = shown
        .harness
        .query_all_by_label(label)
        .find(|node| node.accesskit_node().role() == Role::Slider)
        .ok_or(format!("pas de curseur « {label} »"))?;
    let value = node.accesskit_node().numeric_value();
    Ok((node.rect().center(), value.ok_or("un curseur sans valeur")?))
}

/// Le pointeur sur `at`, puis 600 points de molette vers le bas, sur huit
/// images, comme la capture de la carte (`capture_added.rs`).
fn wheeled(shown: &mut Shown, at: Pos2) {
    shown.harness.hover_at(at);
    shown.harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -600.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    shown.harness.run_steps(8);
}

/// LE CRITÈRE : la molette tournée sur la force du grain ne la change
/// pas, ni à l'écran ni au serveur, même une seconde après.
///
/// La mutation qu'elle tue, dans `rack/fader.rs` : la molette lue par un
/// curseur de l'inspecteur, qui la retire à la zone qui défile et envoie
/// sa valeur 0,4 s après le dernier cran.
#[test]
fn the_wheel_on_an_extension_slider_leaves_its_value() -> TestResult {
    let mut shown = chosen(both, retro()?, ("V1", 180.0))?;
    let (at, before) = slider(&shown, "Force · curseur")?;
    wheeled(&mut shown, at);
    assert_eq!(slider(&shown, "Force · curseur")?.1, before, "montré");
    shown.harness.run_steps(SECOND);
    assert_eq!(edits(&shown), Vec::<serde_json::Value>::new(), "envoyé");
    assert_eq!(slider(&shown, "Force · curseur")?.1, before, "montré");
    Ok(())
}

/// LE CRITÈRE, sur un curseur du cœur : la molette tournée sur le volume
/// d'un clip fait défiler l'inspecteur, qui l'emporte vers le haut, et le
/// volume reste à 100 % sans que rien ne parte.
///
/// La mutation qu'elle tue, dans `rack/fader.rs` : la molette prise par
/// le volume, qui ne défile plus et règle le clip.
#[test]
fn the_wheel_on_a_clip_volume_scrolls_the_inspector_and_sets_nothing() -> TestResult {
    let mut shown = framing::chosen("V1", 180.0)?;
    let at = dial(&mut shown, "Volume du clip")?;
    wheeled(&mut shown, at);
    let (moved, shown_value) = slider(&shown, "Volume du clip")?;
    assert!(
        moved.y < at.y - 100.0,
        "l'inspecteur n'a pas défilé : {at:?} → {moved:?}"
    );
    assert_eq!(shown_value, 100.0, "montré");
    shown.harness.run_steps(SECOND);
    assert_eq!(edits(&shown), Vec::<serde_json::Value>::new(), "envoyé");
    Ok(())
}

/// LE CRITÈRE : un glissé que la fenêtre ne voit pas finir — la carte
/// repliée sous le bouton, puis rouverte — ne laisse au curseur aucune
/// valeur gardée : il montre celle du clip.
///
/// La mutation qu'elle tue, dans `rack/fader.rs` : le geste gardé dans la
/// mémoire d'egui tant qu'aucun relâchement ne l'a vu, montré à la place
/// de la valeur du clip.
#[test]
fn a_drag_ended_out_of_sight_leaves_the_clip_value_shown() -> TestResult {
    let mut shown = chosen(both, retro()?, ("V1", 180.0))?;
    let (at, before) = slider(&shown, "Force · curseur")?;
    press(&mut shown, at, &[-10.0, -20.0]);
    assert_ne!(
        slider(&shown, "Force · curseur")?.1,
        before,
        "le glissé montré"
    );
    let card = Id::new(("inspecteur-section", "Effets d'extension"));
    shown
        .harness
        .ctx
        .data_mut(|data| data.insert_temp(card, false));
    shown.harness.run_steps(2);
    shown.harness.drop_at(at + vec2(-20.0, 0.0));
    shown.harness.hover_at(Pos2::ZERO);
    shown.harness.run_steps(2);
    shown
        .harness
        .ctx
        .data_mut(|data| data.insert_temp(card, true));
    shown.harness.run_steps(2);
    assert_eq!(slider(&shown, "Force · curseur")?.1, before, "montré");
    assert_eq!(edits(&shown), Vec::<serde_json::Value>::new(), "envoyé");
    Ok(())
}
