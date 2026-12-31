//! La timeline pleine hauteur et les panneaux masqués (SV-467), sur
//! l'écran large, les onglets autour : la disposition est celle que
//! l'épreuve pose (`detached.rs`).

use egui::Key;
use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use super::detached::{layout, split, tick};
use super::{Shown, TestResult};
use crate::split::Pane;
use crate::window::header::MASK;
use crate::window::timeline::ROW;

/// Le haut du nœud libellé `label`, le premier s'il y en a plusieurs.
fn top(shown: &Shown, label: &str) -> Result<f32, String> {
    let node = shown.harness.query_all_by_label(label).next();
    node.map(|node| node.rect().top())
        .ok_or_else(|| format!("{label} absent"))
}

/// Vrai si `pane` est masqué.
fn masked(shown: &Shown, pane: Pane) -> bool {
    layout(&shown.harness.ctx).is_some_and(|layout| layout.masks(pane))
}

/// Un clic du pointeur sur le clip de voix de la timeline, le plus à
/// droite des nœuds qui portent son nom : la liste des médias le porte
/// aussi. Au pointeur, pas par l'arbre : egui ne compte un double-clic
/// que de deux appuis du pointeur.
fn clip(shown: &mut Shown) -> TestResult {
    let nodes = shown.harness.query_all_by_label("voix.wav");
    let clip = nodes.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    let at = clip.ok_or("voix.wav absent")?.rect().center();
    shown.harness.hover_at(at);
    shown.harness.drag_at(at);
    shown.harness.step();
    shown.harness.drop_at(at);
    shown.harness.step();
    Ok(())
}

/// `key`, puis deux images, le temps que la disposition l'applique.
fn press(shown: &mut Shown, key: Key) {
    shown.harness.key_press(key);
    shown.harness.run_steps(3);
}

/// LE CRITÈRE : le moniteur parti, la rangée des sous-titres touche le
/// bas de la fenêtre, et les pistes, qui tiennent toutes, ont grandi.
///
/// La mutation qu'elle tue, dans `window/timeline.rs` : la vue allouée à
/// la hauteur de ses pistes au centre, qui laissait un vide gris dessous.
#[test]
fn the_timeline_takes_the_whole_height_when_the_monitor_leaves() -> TestResult {
    let shown = split(&[Pane::Monitor])?;
    let captions = shown.harness.get_by_label("Sous-titres").rect();
    assert!(captions.bottom() > 840.0, "{captions:?}");
    let gap = top(&shown, "Voix")? - top(&shown, "V1")?;
    assert!(gap > ROW + 1.0, "pistes de {gap} points");
    Ok(())
}

/// La mutation qu'elle tue, dans `window/panes.rs` : la timeline
/// agrandie aussi sous le moniteur, qui y perdrait sa place.
#[test]
fn the_monitor_attached_again_gets_back_its_height() -> TestResult {
    let mut shown = split(&[])?;
    let before = top(&shown, "Timeline")?;
    let gap = top(&shown, "Voix")? - top(&shown, "V1")?;
    assert!((gap - ROW).abs() < 0.5, "pistes de {gap} points");
    tick(&mut shown, "Moniteur");
    assert!(top(&shown, "Timeline")? < before - 200.0);
    tick(&mut shown, "Moniteur");
    shown.harness.run_steps(2);
    assert!((top(&shown, "Timeline")? - before).abs() < 0.5);
    Ok(())
}

/// La mutation qu'elle tue, dans `window/header.rs` : une croix sur la
/// timeline, ou une croix qui ne demande rien.
#[test]
fn the_header_cross_masks_its_panel_but_the_timeline_has_none() -> TestResult {
    let mut shown = split(&[])?;
    let crosses = shown
        .harness
        .query_all_by_role_and_label(Role::Button, MASK);
    assert_eq!(crosses.count(), 3);
    let crosses = shown
        .harness
        .query_all_by_role_and_label(Role::Button, MASK);
    let right = crosses.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    right.ok_or("aucune croix")?.click();
    shown.harness.run_steps(3);
    assert!(masked(&shown, Pane::Inspector));
    assert_eq!(shown.harness.query_all_by_label("Inspecteur").count(), 0);
    assert!(
        shown
            .harness
            .query_by_label("Svarog — Inspecteur")
            .is_none()
    );
    Ok(())
}

/// La mutation qu'elle tue, dans `window/menus/keys.rs` : une touche qui
/// masque un autre panneau, ou qui ne réaffiche pas.
#[test]
fn f4_masks_the_inspector_and_shows_it_again() -> TestResult {
    let mut shown = split(&[])?;
    press(&mut shown, Key::F4);
    assert!(masked(&shown, Pane::Inspector));
    assert!(!masked(&shown, Pane::Sources));
    press(&mut shown, Key::F4);
    assert!(!masked(&shown, Pane::Inspector));
    let headers = shown.harness.query_all_by_label("Inspecteur");
    assert!(headers.count() > 0);
    Ok(())
}

/// La mutation qu'elle tue, dans `window/panes.rs` : un moniteur masqué
/// qui laisserait la timeline sous un centre vide.
#[test]
fn a_masked_monitor_gives_the_whole_height_to_the_timeline() -> TestResult {
    let mut shown = split(&[])?;
    press(&mut shown, Key::F3);
    assert!(masked(&shown, Pane::Monitor));
    assert!(top(&shown, "Timeline")? < 200.0);
    let captions = shown.harness.get_by_label("Sous-titres").rect();
    assert!(captions.bottom() > 840.0, "{captions:?}");
    Ok(())
}

/// La mutation qu'elle tue, dans `window/menus/windows.rs` : une entrée
/// d'Affichage qui ne masque rien.
#[test]
fn the_view_menu_masks_the_sources() -> TestResult {
    let mut shown = split(&[])?;
    shown.harness.get_by_label("Affichage").click();
    shown.harness.run_steps(2);
    shown.harness.get_by_label("Sources F2").click();
    shown.harness.run_steps(3);
    assert!(masked(&shown, Pane::Sources));
    Ok(())
}

/// La mutation qu'elle tue, dans `window/grip/touch.rs` : un clic qui
/// rouvrirait l'inspecteur masqué, ou un double-clic qui ne le rouvre pas.
#[test]
fn a_click_keeps_the_inspector_masked_and_a_double_click_shows_it() -> TestResult {
    let mut shown = split(&[])?;
    press(&mut shown, Key::F4);
    clip(&mut shown)?;
    // Plus d'une seconde : egui compterait le double-clic d'après pour
    // un triple.
    shown.harness.run_steps(90);
    assert!(masked(&shown, Pane::Inspector));
    clip(&mut shown)?;
    clip(&mut shown)?;
    shown.harness.run_steps(3);
    assert!(!masked(&shown, Pane::Inspector));
    Ok(())
}
