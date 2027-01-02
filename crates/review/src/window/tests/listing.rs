//! La liste « Ajouter un effet » quand beaucoup de paquets d'effets sont
//! installés (SV-550) : chaque effet s'y atteint, le dernier aussi, à la
//! souris comme au clavier.
//!
//! Les effets offerts sont ceux des quatre paquets d'effets du dépôt
//! (`examples/extensions/` : Étalonnage, Rétro, Studio son, Voix nette),
//! lus comme la fenêtre les lit : vingt-quatre sur un clip vidéo, plus
//! que la hauteur d'un écran.

use std::error::Error as StdError;
use std::fs;

use egui::{Event, Key, Modifiers, MouseWheelUnit, TouchPhase, vec2};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::extending::chosen;
use super::mouse::{accepts, edits};
use super::{Shown, TestResult};
use crate::extension::{Offers, scan};

/// Les manifestes des paquets d'effets du dépôt, par dossier.
const PACKAGES: [(&str, &str); 4] = [
    (
        "etalonnage",
        include_str!("../../../../../examples/extensions/etalonnage/extension.toml"),
    ),
    (
        "retro",
        include_str!("../../../../../examples/extensions/retro/extension.toml"),
    ),
    (
        "studio-son",
        include_str!("../../../../../examples/extensions/studio-son/extension.toml"),
    ),
    (
        "voix-nette",
        include_str!("../../../../../examples/extensions/voix-nette/extension.toml"),
    ),
];

/// Le dernier effet de la liste d'un clip vidéo : le dernier de Voix
/// nette, dernier paquet par dossier.
const LAST: &str = "Bourdonnement · Voix nette";

/// Les effets des quatre paquets, lus d'un dossier comme la fenêtre lit
/// celui des données.
fn all() -> Result<Offers, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-liste-{}", std::process::id()));
    for (folder, manifest) in PACKAGES {
        fs::create_dir_all(dir.join(folder))?;
        fs::write(dir.join(folder).join("extension.toml"), manifest)?;
    }
    // Les modèles de RNNoise que Voix nette nomme : la fenêtre ne vérifie
    // que leur présence, jamais leur contenu.
    fs::create_dir_all(dir.join("voix-nette").join("modeles"))?;
    for model in ["sh", "bd", "lq"] {
        fs::write(
            dir.join("voix-nette")
                .join("modeles")
                .join(format!("{model}.rnnn")),
            "",
        )?;
    }
    let offers = Offers::of(&scan(&dir));
    let count = offers.all().len();
    if count < 24 {
        return Err(format!("{count} effets offerts, 24 attendus").into());
    }
    Ok(offers)
}

/// La hauteur de la fenêtre basse, en points.
const LOW: f32 = 560.0;
/// La hauteur d'un écran haut, en points : 1440 pixels.
const TALL: f32 = 1_440.0;

/// Le clip de `spot` choisi dans la fenêtre large, la liste ouverte.
fn opened(spot: (&str, f32)) -> Result<Shown, Box<dyn StdError>> {
    let mut shown = chosen(accepts, all()?, spot)?;
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(2);
    Ok(shown)
}

/// Le clip vidéo choisi dans une fenêtre basse, où ses vingt-quatre
/// effets ne tiennent ni au-dessus ni au-dessous du choix.
fn low() -> Result<Shown, Box<dyn StdError>> {
    let mut shown = chosen(accepts, all()?, ("V1", 180.0))?;
    shown.harness.set_size(vec2(1_600.0, LOW));
    shown.harness.run_steps(8);
    // L'inspecteur défilé jusqu'au choix, sous le bas d'un écran si bas.
    shown
        .harness
        .get_by_label("Ajouter un effet")
        .scroll_to_me();
    shown.harness.run_steps(8);
    Ok(shown)
}

/// Ce que `set_clip` envoie pour le clip `clip` qui reçoit le
/// bourdonnement de Voix nette.
fn hum(clip: &str) -> Value {
    json!({
        "op": "set_clip",
        "clip_id": clip,
        "extension_effects": [{ "extension": "voix-nette", "effect": "bourdonnement" }],
    })
}

/// Le choix `label` cliqué là où il se montre, puis la réponse.
fn clicked(shown: &mut Shown, label: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    shown.until_answered()
}

/// LE CRITÈRE : sur la voix, les quatorze effets de son tiennent dans
/// la liste, rangés sous leur paquet, et le dernier s'ajoute d'un clic
/// là où il se montre.
///
/// La mutation qu'elle tue, dans `inspector/added/choice.rs` : la liste
/// laissée à la hauteur d'egui, 200 points, sept choix ; le clic sur le
/// quatorzième tombait hors de la liste, qui se fermait.
#[test]
fn the_last_sound_effect_is_added_with_a_click_where_it_shows() -> TestResult {
    let mut shown = opened(("Voix", 200.0))?;
    clicked(&mut shown, LAST)?;
    assert_eq!(edits(&shown), [hum("9")]);
    Ok(())
}

/// Chaque paquet a son intertitre, et ses effets dessous disent, à un
/// lecteur d'écran, leur titre et leur paquet : les deux « Écho » se
/// départagent.
#[test]
fn the_effects_are_listed_under_their_package() -> TestResult {
    let shown = opened(("Voix", 200.0))?;
    for package in ["Rétro", "Studio son", "Voix nette"] {
        assert!(shown.shows(package), "pas d'intertitre « {package} »");
    }
    for echo in ["Écho · Rétro", "Écho · Studio son"] {
        let count = shown.harness.query_all_by_label(echo).count();
        assert_eq!(count, 1, "« {echo} »");
    }
    Ok(())
}

/// LE CRITÈRE : sur un clip vidéo, vingt-quatre effets, plus que
/// l'écran : les flèches mènent au dernier, la liste le suit dans la
/// vue, et Entrée l'ajoute.
///
/// La mutation qu'elle tue : le choix qui prend le focus sans s'amener
/// dans la vue ; le dernier restait sous le bas de l'écran.
#[test]
fn the_keyboard_reaches_the_last_of_a_long_list_and_adds_it() -> TestResult {
    let mut shown = low()?;
    shown.harness.get_by_label("Ajouter un effet").focus();
    shown.harness.run_steps(2);
    shown.harness.key_press(Key::Enter);
    shown.harness.run_steps(2);
    for _ in 0..60 {
        if shown.harness.get_by_label(LAST).is_focused() {
            break;
        }
        shown.harness.key_press(Key::ArrowDown);
        shown.harness.run_steps(2);
    }
    shown.harness.run_steps(8);
    let last = shown.harness.get_by_label(LAST);
    assert!(last.is_focused(), "le dernier effet n'a pas le focus");
    let screen = shown.harness.ctx.content_rect();
    assert!(
        screen.contains_rect(last.rect()),
        "hors de la vue : {:?}",
        last.rect()
    );
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_answered()?;
    assert_eq!(edits(&shown), [hum("7")]);
    Ok(())
}

/// LE CRITÈRE : sur un écran haut, la liste des vingt-quatre effets
/// prend la place qu'il lui laisse, et le dernier s'ajoute d'un clic là
/// où il se montre.
///
/// La mutation qu'elle tue, dans `inspector/added/choice.rs` : la liste
/// bornée aux 400 points où egui la mesure à son ouverture.
#[test]
fn a_tall_screen_shows_the_whole_long_list() -> TestResult {
    let mut shown = chosen(accepts, all()?, ("V1", 180.0))?;
    shown.harness.set_size(vec2(1_600.0, TALL));
    shown.harness.run_steps(8);
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(2);
    clicked(&mut shown, LAST)?;
    assert_eq!(edits(&shown), [hum("7")]);
    Ok(())
}

/// La molette sur la liste des vingt-quatre effets mène au dernier,
/// qu'un clic ajoute.
#[test]
fn the_wheel_reaches_the_last_of_a_long_list() -> TestResult {
    let mut shown = low()?;
    shown.harness.get_by_label("Ajouter un effet").click();
    shown.harness.run_steps(2);
    let first = shown.harness.get_by_label("Roues de couleur · Étalonnage");
    shown.harness.hover_at(first.rect().center());
    shown.harness.event(Event::MouseWheel {
        unit: MouseWheelUnit::Point,
        delta: vec2(0.0, -2_000.0),
        phase: TouchPhase::Move,
        modifiers: Modifiers::NONE,
    });
    shown.harness.run_steps(8);
    clicked(&mut shown, LAST)?;
    assert_eq!(edits(&shown), [hum("7")]);
    Ok(())
}

/// LE CRITÈRE (SV-553) : aucun effet n'est pris d'avance ; depuis le
/// bouton, la liste ouverte au clavier, la première flèche donne le focus
/// au premier effet, même quand la liste s'ouvre au-dessus du bouton.
///
/// La mutation qu'elle tue, dans `inspector/dropdown.rs` : la flèche
/// laissée à egui, qui cherche le widget le plus proche dans sa
/// direction, sous le bouton quand la liste est au-dessus.
#[test]
fn the_first_arrow_focuses_the_first_effect() -> TestResult {
    let mut shown = low()?;
    shown.harness.get_by_label("Ajouter un effet").focus();
    shown.harness.run_steps(2);
    shown.harness.key_press(Key::Enter);
    shown.harness.run_steps(2);
    shown.harness.key_press(Key::ArrowDown);
    shown.harness.run_steps(4);
    let first = shown.harness.get_by_label("Roues de couleur · Étalonnage");
    assert!(first.is_focused(), "le premier effet n'a pas le focus");
    Ok(())
}
