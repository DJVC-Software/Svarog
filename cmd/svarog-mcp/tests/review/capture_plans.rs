//! L'image de l'onglet qu'une extension déclare (SV-498) : l'exemple
//! `plans` lancé pour de bon sur le montage de test servi en HTTP, ses
//! blocs dessinés par la fenêtre (titre, constat, graphique, tableau,
//! bouton), en grande fenêtre puis en 1280 × 720. Ce que `just capture`
//! écrit dans `target/captures/`.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Bench, SystemFont};

use super::example::Asleep;
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/extensions-onglet-blocs.png";
const SMALL: &str = "../../target/captures/extensions-onglet-blocs-1280.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extension_tab_of_blocks_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-onglet-blocs")?;
    if !montage::write(&site, "capture-onglet-blocs")? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let (mut shown, session) = Shown::served(&site, &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    let plans = super::example::only(&examples, "plans");
    let wake: Arc<dyn svarog_review::Wake> = Arc::new(Asleep);
    let journals = site.dir.join("journaux");
    let bench = Bench::start(
        runtime.runtime()?.handle(),
        plans,
        &journals,
        (session, wake),
    );
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.extend(bench);
    shown.harness.step();
    shown.harness.run_steps(32);
    shown.harness.get_by_label("Plans").click();
    shown.until(|shown| shown.shows("Durée des plans"))?;
    for _ in 0..4 {
        shown.harness.step();
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}
