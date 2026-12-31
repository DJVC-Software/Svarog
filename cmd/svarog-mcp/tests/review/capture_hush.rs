//! L'image de « Couper les silences » (SV-429), sur la voix de test de
//! `hushing.rs` : les coupes proposées en rouge sur la timeline, la
//! seconde décochée pour la garder, puis la timeline une fois appliquées
//! les deux. Ce que `just capture` écrit dans
//! `target/captures/silences-proposees.png` et `silences-coupees.png`,
//! et la durée de la voix avant et après sur la sortie de l'épreuve.

use std::error::Error as StdError;
use std::path::Path;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_review::SystemFont;

use super::hushing::{SCREEN, click, hushed, proposed, spoken};
use super::paint::Painter;
use super::patience::answered;
use super::shown::Shown;
use super::written;
use super::{Bounded, Site};

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
#[expect(
    clippy::print_stdout,
    reason = "la mesure se lit sur la sortie de `just capture`"
)]
fn the_proposed_silences_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-silences")?;
    if !spoken(&site)? {
        return Ok(());
    }
    let before = length(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = hushed(&site, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.harness.run_steps(3);
    untick(&mut shown, 1)?;
    save(&painter, &shown, "silences-proposees.png")?;
    untick(&mut shown, 1)?;
    click(&mut shown, "Appliquer")?;
    answered(&mut shown)?;
    shown.harness.run_steps(3);
    save(&painter, &shown, "silences-coupees.png")?;
    println!("voix : {before} avant, {} après", length(&site)?);
    Ok(())
}

/// La case de la coupe de rang `rank`, cochée ou décochée d'un clic.
fn untick(shown: &mut Shown, rank: usize) -> Result<(), Box<dyn StdError>> {
    let label = proposed(shown).get(rank).cloned().ok_or("coupe absente")?;
    let node = shown
        .harness
        .query_all_by_label(&label)
        .find(|node| node.accesskit_node().role() == Role::CheckBox);
    node.ok_or("case absente")?.click();
    shown.harness.run_steps(3);
    Ok(())
}

/// La fin du dernier clip de la voix, telle qu'une seconde session la lit.
fn length(site: &Site) -> Result<String, Box<dyn StdError>> {
    let read = written::read(site)?;
    let last = read.clips.last().ok_or("aucun clip")?;
    Ok(last[3].clone())
}

fn save(painter: &Painter, shown: &Shown, name: &str) -> Result<(), Box<dyn StdError>> {
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/captures")
        .join(name);
    painter.paint(&shown.harness).save(&path)
}
