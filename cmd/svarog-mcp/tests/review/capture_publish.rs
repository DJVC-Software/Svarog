//! « Enregistrer l'image… » et « Copier les chapitres » (SV-448), en
//! images, sur le projet de test marqué de trois chapitres : le menu
//! Fichier (`target/captures/publier-menu.png`), le clic droit sur le
//! moniteur (`target/captures/publier-moniteur.png`), puis les chapitres
//! copiés et ce que `YouTube` en refuserait
//! (`target/captures/publier-chapitres.png`). Le texte copié va au
//! journal.

// Le texte copié se lit dans le journal de la capture.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::path::Path;

use egui::{OutputCommand, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;
use svarog_timeline::{Marker, MarkerColor, Timecode};

use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_image_and_chapters_entries_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-publier")?;
    if !montage::write(&site, "capture-publier")? {
        return Ok(());
    }
    chaptered(&site)?;
    let captures = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures");
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Moniteur")?;
    shown.harness.get_by_label("Fichier").click();
    shown.harness.run_steps(3);
    let menu = painter.paint(&shown.harness);
    menu.save(&captures.join("publier-menu.png"))?;
    shown.harness.key_press(egui::Key::Escape);
    shown.harness.run_steps(2);
    shown.harness.get_by_label("Moniteur").click_secondary();
    shown.harness.run_steps(3);
    let monitor = painter.paint(&shown.harness);
    monitor.save(&captures.join("publier-moniteur.png"))?;
    shown.harness.get_by_label("Copier les chapitres").click();
    shown.harness.step();
    eprintln!("chapitres copiés :\n{}", copied(&shown).unwrap_or_default());
    shown.harness.run_steps(3);
    painter
        .paint(&shown.harness)
        .save(&captures.join("publier-chapitres.png"))
}

/// Trois marqueurs nommés sur le projet de test fermé, le dernier à 3 s
/// de la fin des 11 s.
fn chaptered(site: &Site) -> Result<(), Box<dyn StdError>> {
    montage::rewrite(&site.project(), |timeline| {
        for (at, label) in [(0, "Ouverture"), (4, "Le marché"), (8, "Le duel")] {
            let marker = Marker {
                id: timeline.fresh()?,
                at: Timecode::new(at, 1)?,
                label: label.to_owned(),
                color: MarkerColor::Blue,
                note: None,
            };
            timeline.markers_mut().insert(marker)?;
        }
        Ok(())
    })
}

/// Le texte que la dernière image a mis dans le presse-papiers.
fn copied(shown: &Shown) -> Option<String> {
    let commands = &shown.harness.output().platform_output.commands;
    commands.iter().find_map(|command| match command {
        OutputCommand::CopyText(text) => Some(text.clone()),
        _ => None,
    })
}
