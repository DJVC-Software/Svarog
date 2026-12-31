//! Les panneaux du montage dans leurs fenêtres (SV-456), sur l'écran
//! large : la disposition est celle que l'épreuve pose ([`split`]), et
//! le harnais applique ce que la fenêtre demande, comme les onglets.
//!
//! `egui_kittest` n'ouvre pas de fenêtre native : egui y dessine chaque
//! viewport en fenêtre flottante dans la principale, par le même code. Ce
//! qui se lit ici est donc ce que la fenêtre détachée montre ; sa case de
//! fermeture et son clavier à elle ne s'éprouvent qu'au niveau de l'état
//! (`split/tests.rs`, `split/relay.rs`).

use egui::accesskit::Role;
use egui::{Context, Id, Modifiers, pos2};
use egui_kittest::kittest::{NodeT, Queryable};

use super::mouse::accepts;
use super::{Shown, TestResult};
use crate::split::{Layout, Pane};

fn key() -> Id {
    Id::new("épreuve : disposition des fenêtres")
}

/// La disposition que l'épreuve a posée, telle que la fenêtre l'a laissée.
pub(super) fn layout(ctx: &Context) -> Option<Layout> {
    ctx.data(|data| data.get_temp(key()))
}

/// Garde `layout` pour l'image suivante.
pub(super) fn keep(ctx: &Context, layout: Layout) {
    ctx.data_mut(|data| data.insert_temp(key(), layout));
}

/// La fenêtre sur l'écran large, les onglets autour, `panes` détachés.
pub(super) fn split(panes: &[Pane]) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(accepts)?;
    let mut layout = Layout::default();
    for pane in panes {
        layout.detach(*pane, None);
    }
    keep(&shown.harness.ctx, layout);
    shown.until(|shown| {
        shown
            .harness
            .query_all_by_label("voix.wav")
            .next()
            .is_some()
    })?;
    shown.harness.run_steps(2);
    Ok(shown)
}

/// Ce qui a sa fenêtre.
fn detached(shown: &Shown) -> Vec<Pane> {
    let layout = layout(&shown.harness.ctx).unwrap_or_default();
    layout
        .windows()
        .iter()
        .map(|placement| placement.pane)
        .collect()
}

/// Vrai si la fenêtre titrée `title` est montrée.
fn window(shown: &Shown, title: &str) -> bool {
    shown.harness.query_by_label(title).is_some()
}

/// Le menu Affichage, puis « Ouvrir dans une fenêtre › », puis la case
/// de `pane`.
pub(super) fn tick(shown: &mut Shown, pane: &str) {
    shown.harness.get_by_label("Affichage").click();
    shown.harness.run_steps(2);
    shown
        .harness
        .get_by_label("Ouvrir dans une fenêtre ›")
        .hover();
    shown.harness.run_steps(3);
    shown
        .harness
        .get_by_role_and_label(Role::CheckBox, pane)
        .click();
    shown.harness.run_steps(3);
}

/// Les identifiants des clips choisis.
fn chosen(shown: &Shown) -> Vec<String> {
    let window = shown.harness.state().as_ref();
    let ids = window
        .map(|window| window.hand.chosen())
        .unwrap_or_default();
    ids.into_iter().map(|id| id.0).collect()
}

/// La mutation qu'elle tue, dans `window/menus/windows.rs` : une case qui
/// ne demande rien, ou la pièce d'à côté.
#[test]
fn the_view_menu_opens_the_monitor_in_its_own_window() -> TestResult {
    let mut shown = split(&[])?;
    assert!(!window(&shown, "Svarog — Moniteur"));
    tick(&mut shown, "Moniteur");
    assert_eq!(detached(&shown), vec![Pane::Monitor]);
    shown.harness.run_steps(2);
    assert!(window(&shown, "Svarog — Moniteur"));
    Ok(())
}

/// La mutation qu'elle tue, dans `window/panes.rs` : un panneau dessiné
/// deux fois, ou un centre laissé vide quand le moniteur part.
#[test]
fn what_stays_fills_the_main_window_when_monitor_and_timeline_leave() -> TestResult {
    let shown = split(&[Pane::Monitor, Pane::Timeline])?;
    for title in ["Svarog — Moniteur", "Svarog — Timeline"] {
        assert!(window(&shown, title), "{title}");
    }
    // Les en-têtes ne sont que dans la principale : seuls les deux
    // panneaux restés y en ont un.
    let headers = shown
        .harness
        .query_all_by_role_and_label(Role::Button, "Ouvrir dans une fenêtre")
        .count();
    assert_eq!(headers, 2);
    // Les sources ont pris le centre : leur en-tête s'étend bien au-delà
    // de la largeur d'un panneau de côté.
    let header = shown.harness.get_by_label("Sources").rect();
    assert!(header.width() > 600.0, "{header:?}");
    Ok(())
}

/// La mutation qu'elle tue, dans `window/header.rs` : un bouton qui ne
/// demande rien.
#[test]
fn the_header_button_opens_its_panel_in_a_window() -> TestResult {
    let mut shown = split(&[])?;
    let buttons = shown
        .harness
        .query_all_by_role_and_label(Role::Button, "Ouvrir dans une fenêtre");
    // L'inspecteur est le plus à droite.
    let right = buttons.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    right.ok_or("aucun en-tête")?.click();
    shown.harness.run_steps(3);
    assert_eq!(detached(&shown), vec![Pane::Inspector]);
    assert!(window(&shown, "Svarog — Inspecteur"));
    Ok(())
}

/// La mutation qu'elle tue, dans `split/tear.rs` : un lâcher hors de la
/// fenêtre qui ne détache pas, ou un lâcher dedans qui détache.
#[test]
fn a_panel_header_dragged_out_of_the_window_opens_its_panel() -> TestResult {
    let mut shown = split(&[])?;
    let header = shown.harness.get_by_label("Sources").rect().center();
    let inside = pos2(800.0, 400.0);
    for (to, expected) in [
        (inside, vec![]),
        (pos2(1_700.0, 400.0), vec![Pane::Sources]),
    ] {
        shown.harness.hover_at(header);
        shown.harness.drag_at(header);
        shown.harness.run_steps(2);
        shown.harness.hover_at(to);
        shown.harness.run_steps(2);
        shown.harness.drop_at(to);
        shown.harness.run_steps(3);
        assert_eq!(detached(&shown), expected, "lâché en {to:?}");
    }
    assert!(window(&shown, "Svarog — Sources"));
    Ok(())
}

/// La mutation qu'elle tue : un état recopié pour la fenêtre détachée, qui
/// perdrait la sélection au détachement ou au rattachement.
#[test]
fn the_selection_survives_detaching_and_attaching_the_timeline() -> TestResult {
    let mut shown = split(&[])?;
    let clips = shown.harness.query_all_by_label("plan2.mp4");
    let clip = clips.max_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    clip.ok_or("plan2.mp4 absent")?
        .click_modifiers(Modifiers::NONE);
    shown.harness.run_steps(2);
    let before = chosen(&shown);
    assert_eq!(before.len(), 1);
    tick(&mut shown, "Timeline");
    shown.harness.run_steps(2);
    assert!(window(&shown, "Svarog — Timeline"));
    assert_eq!(chosen(&shown), before);
    shown.harness.get_by_label("Affichage").click();
    shown.harness.run_steps(2);
    shown.harness.get_by_label("Tout rattacher Échap").click();
    shown.harness.run_steps(3);
    assert!(detached(&shown).is_empty());
    assert!(!window(&shown, "Svarog — Timeline"));
    assert_eq!(chosen(&shown), before);
    Ok(())
}

/// La mutation qu'elle tue, dans `window/menus/windows.rs` : des entrées
/// offertes là où rien ne garderait la disposition.
#[test]
fn without_tabs_around_nothing_detaches() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until(|shown| {
        shown
            .harness
            .query_all_by_label("voix.wav")
            .next()
            .is_some()
    })?;
    let headers = shown
        .harness
        .query_all_by_role_and_label(Role::Button, "Ouvrir dans une fenêtre")
        .count();
    assert_eq!(headers, 0);
    shown.harness.get_by_label("Affichage").click();
    shown.harness.run_steps(2);
    let entry = shown.harness.get_by_label("Ouvrir dans une fenêtre");
    assert!(entry.accesskit_node().is_disabled());
    Ok(())
}
