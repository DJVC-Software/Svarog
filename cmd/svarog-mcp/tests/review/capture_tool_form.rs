//! L'image du formulaire d'un outil d'extension (SV-549) : « Détecter et
//! suivre le sujet » du paquet Suivi de mouvement, lancé pour de bon, dans
//! l'onglet Extensions. Ses champs y suivent l'ordre où le paquet les
//! déclare, « Usage » d'abord, et le lissage s'y lit « 0,2 ». Le formulaire
//! ne demande pas `cv2` : seul l'appel le charge. En grande fenêtre, puis
//! en 1280 × 720. Ce que `just capture` écrit dans `target/captures/`.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{Bench, Session, SystemFont};

use super::example::{Asleep, example, only};
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

const LARGE: &str = "../../target/captures/formulaire-extension.png";
const SMALL: &str = "../../target/captures/formulaire-extension-1280.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extension_tool_form_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let test = "the_extension_tool_form";
    let Some(examples) = example(test) else {
        return Ok(());
    };
    let site = Site::new("capture-formulaire")?;
    if !montage::write(&site, "capture-formulaire")? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 1000.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    let bench = launched(&runtime, &examples, &site)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.extend(bench);
    shown.harness.step();
    shown.harness.get_by_label("Extensions").scroll_to_me();
    shown.harness.run_steps(32);
    shown.harness.get_by_label("Extensions").click();
    // L'extension ne réveille personne : seules des images montrent
    // qu'elle est prête.
    shown.until(|shown| shown.shows("Détecter et suivre le sujet"))?;
    shown.harness.run_steps(8);
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter.paint(&shown.harness).save(&root.join(LARGE))?;
    shown.harness.set_size(vec2(1280.0, 720.0));
    shown.harness.run_steps(8);
    painter.paint(&shown.harness).save(&root.join(SMALL))?;
    Ok(())
}

/// Le paquet Suivi de mouvement lancé, sans serveur à qui parler : le
/// formulaire n'en demande pas.
fn launched(runtime: &Bounded, examples: &Path, site: &Site) -> Result<Bench, Box<dyn StdError>> {
    let session = Session {
        server: String::new(),
        token: None,
        project: String::new(),
    };
    let wake: Arc<dyn svarog_review::Wake> = Arc::new(Asleep);
    Ok(Bench::start(
        runtime.runtime()?.handle(),
        only(examples, "suivi"),
        &site.dir.join("journaux"),
        (session, wake),
    ))
}
