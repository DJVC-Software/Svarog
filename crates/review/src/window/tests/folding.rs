//! L'inspecteur d'un clip en cartes repliables (SV-410) : un clic sur la
//! tête d'une section la replie et cache ses réglages, un second la
//! déplie ; le repli tient d'un clip à l'autre.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan2
//! sur [120, 240) pixels, plan3 sur [240, 360).

use egui::Pos2;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use super::mouse::{accepts, on, press, release};
use super::{Shown, TestResult};

/// Le clip sous `clip` choisi d'un clic.
fn choose(shown: &mut Shown, clip: Pos2) {
    press(shown, clip, &[]);
    release(shown, clip);
    shown.harness.step();
}

/// Vrai si un nœud porte `label` : un réglage glissé en porte deux, son
/// libellé et le réglage lui-même.
fn shows(shown: &Shown, label: &str) -> bool {
    shown.harness.query_all_by_label(label).next().is_some()
}

/// Un clic sur la tête de section `title`, amenée dans la vue : le suivi
/// du sujet (SV-502) pousse les cartes d'après sous le bas de l'inspecteur.
fn toggle(shown: &mut Shown, title: &str) {
    let head = shown.harness.get_by_role_and_label(Role::Button, title);
    head.scroll_to_me();
    // Le défilement d'egui s'anime : quelques images pour qu'il arrive.
    shown.harness.run_steps(20);
    shown
        .harness
        .get_by_role_and_label(Role::Button, title)
        .click();
    shown.harness.run_steps(2);
}

/// Le critère du repli : « Couleur » repliée cache la luminosité et laisse
/// la transformation ; le clip voisin choisi, elle reste repliée ; un
/// second clic la déplie.
///
/// Les mutations qu'elle tue, dans `window/inspector/fold.rs` : le clic
/// jamais lu ; le repli oublié à l'image suivante ; le corps montré replié.
#[test]
fn a_click_on_a_section_head_folds_it_and_a_second_unfolds_it() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    // Pris avant tout choix : l'inspecteur nomme ensuite V1 aussi.
    let (plan2, plan3) = (on(&shown, "V1", 180.0)?, on(&shown, "V1", 300.0)?);
    choose(&mut shown, plan2);
    assert!(shows(&shown, "Luminosité"));
    toggle(&mut shown, "Couleur");
    assert!(!shows(&shown, "Luminosité"), "la couleur repliée");
    assert!(shows(&shown, "Échelle"), "la transformation reste");
    choose(&mut shown, plan3);
    assert!(!shows(&shown, "Luminosité"), "repliée d'un clip à l'autre");
    toggle(&mut shown, "Couleur");
    assert!(shows(&shown, "Luminosité"));
    Ok(())
}
