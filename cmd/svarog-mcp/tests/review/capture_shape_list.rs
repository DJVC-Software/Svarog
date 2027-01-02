//! L'image d'une liste longue de l'inspecteur (SV-553) : la transition de
//! la coupe de 6 s du projet de test choisie, sa liste « Forme » ouverte,
//! vingt-trois formes. La liste reste dans l'inspecteur : elle couvre la
//! colonne des valeurs et prend la hauteur libre, barre pleine. Ce que
//! `just capture` écrit dans `target/captures/liste-formes.png`, et
//! `liste-formes-1280.png` où elle ne tient pas et défile.

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::SystemFont;

use super::paint::Painter;
use super::patience::patiently;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La coupe de 6 s de V1, qui porte une transition.
const CUT: &str = "Coupe de V1 à 00:00:06.000";

/// La liste « Forme » de la transition choisie, peinte dans `picture`
/// sur un écran de `screen` points.
fn shapes(screen: [f32; 2], tag: &str, picture: &str) -> Result<(), Box<dyn StdError>> {
    let site = Site::new(tag)?;
    if !montage::write(&site, tag)? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(screen[0], screen[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shown.shows(CUT))?;
    shown.harness.get_by_label(CUT).click();
    shown.harness.step();
    patiently(&mut shown, |shown| shown.shows("Retirer la transition"))?;
    let list = shown
        .harness
        .query_all_by_label("Forme")
        .find(|node| node.accesskit_node().role() == Role::ComboBox)
        .ok_or("pas de liste « Forme »")?;
    list.click();
    shown.harness.run_steps(4);
    // Le pointeur sur un choix, pour que la barre pleine et le survol se
    // voient.
    let hovered = shown.harness.query_all_by_label("Poussée haut").last();
    hovered.ok_or("la liste ne s'ouvre pas")?.hover();
    shown.harness.run_steps(4);
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_shape_list_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    shapes(
        [1600.0, 900.0],
        "capture-liste-formes",
        "../../target/captures/liste-formes.png",
    )?;
    shapes(
        [1280.0, 720.0],
        "capture-liste-formes-1280",
        "../../target/captures/liste-formes-1280.png",
    )
}
