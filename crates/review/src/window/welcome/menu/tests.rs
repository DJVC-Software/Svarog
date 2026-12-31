//! Les menus sur l'accueil (SV-418) : les entrées de montage grisées, et
//! celles du projet menées comme les grandes actions et les récents.

use egui::vec2;
use egui_kittest::kittest::{NodeT, Queryable};

use super::super::Wish;
use super::super::tests::{Shown, TestResult, folder, recent, shown};
use crate::domain::{Choice, Start};

/// Le menu `menu` ouvert.
fn unfold(harness: &mut Shown, menu: &str) {
    harness.get_by_label(menu).click();
    harness.run_steps(2);
}

/// Vrai si l'entrée `entry` du menu ouvert est grisée.
fn grayed(harness: &Shown, entry: &str) -> bool {
    harness.get_by_label(entry).accesskit_node().is_disabled()
}

/// Sans projet, ce qui monte est grisé ; créer, ouvrir et quitter ne le
/// sont pas.
///
/// La mutation qu'elle tue, dans `window/welcome/menu.rs` : l'accueil qui
/// offrirait l'édition d'un projet qu'il n'a pas.
#[test]
fn without_a_project_the_montage_entries_are_grayed() {
    let mut harness = shown(Start::default(), vec2(1_204.0, 748.0));
    unfold(&mut harness, "Fichier");
    for entry in [
        "Importer un média… Ctrl+I",
        "Exporter… Ctrl+E",
        "Fermer le projet Ctrl+W",
    ] {
        assert!(grayed(&harness, entry), "{entry}");
    }
    for entry in ["Nouveau projet Ctrl+N", "Ouvrir… Ctrl+O", "Quitter Ctrl+Q"] {
        assert!(!grayed(&harness, entry), "{entry}");
    }
    assert!(grayed(&harness, "Enregistrer Ctrl+S"));
    harness.key_press(egui::Key::Escape);
    unfold(&mut harness, "Édition");
    for entry in [
        "Annuler Ctrl+Z",
        "Coller Ctrl+V",
        "Tout sélectionner Ctrl+A",
    ] {
        assert!(grayed(&harness, entry), "{entry}");
    }
}

/// Fichier › Ouvrir… déplie l'ouverture, comme sa grande action.
///
/// La mutation qu'elle tue, dans `window/welcome/menu.rs` : l'entrée qui
/// ne déplie rien.
#[test]
fn fichier_ouvrir_unfolds_the_open_panel() {
    let mut harness = shown(Start::default(), vec2(1_204.0, 748.0));
    assert!(harness.query_by_label("Nom").is_some());
    unfold(&mut harness, "Fichier");
    harness.get_by_label("Ouvrir… Ctrl+O").click();
    harness.run_steps(2);
    let field = egui::accesskit::Role::TextInput;
    assert!(harness.query_by_role_and_label(field, "Fichier").is_some());
    assert!(harness.query_by_label("Nom").is_none());
}

/// Fichier › Projets récents › Essai lance Essai ; un récent introuvable
/// n'y est pas.
///
/// La mutation qu'elle tue, dans `window/welcome/menu.rs` : le récent
/// choisi jamais lancé.
#[test]
fn a_recent_from_the_menu_launches_it() -> TestResult {
    let dir = folder("menu-recents")?;
    let essai = recent(&dir, "Essai", false)?;
    let start = Start {
        recents: vec![essai.clone(), recent(&dir, "Disparu", true)?],
        ..Start::default()
    };
    let mut harness = shown(start, vec2(1_204.0, 748.0));
    // La ligne de la page, seule avant que le sous-menu s'ouvre.
    assert_eq!(harness.query_all_by_label("Essai").count(), 1);
    unfold(&mut harness, "Fichier");
    // Le sous-menu s'ouvre au survol du pointeur, pas au clic d'accessibilité.
    let entry = harness.get_by_label("Projets récents ›").rect().center();
    harness.hover_at(entry);
    harness.run_steps(2);
    assert_eq!(harness.query_all_by_label("Essai").count(), 2);
    assert_eq!(harness.query_all_by_label("Disparu").count(), 0);
    // Le sous-menu se dessine après la page.
    harness
        .get_all_by_label("Essai")
        .last()
        .ok_or("Essai absent")?
        .click();
    harness.step();
    let launched = Wish::Launch(Choice::Open(essai.path));
    assert_eq!(harness.state().1, [launched]);
    Ok(())
}
