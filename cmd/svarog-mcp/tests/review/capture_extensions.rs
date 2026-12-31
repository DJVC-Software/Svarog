//! L'image de la section Extensions de Réglages (SV-407) : une extension
//! valide et activée, sa commande exacte, et une extension refusée avec sa
//! raison, puis la même après Recharger (SV-498) ; et celle de l'onglet Extensions de la page Montage (SV-408),
//! sur l'extension d'exemple lancée pour de bon. Ce que `just capture`
//! écrit dans `target/captures/`.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{
    Accounts, Analytics, Bench, BufferKeys, Catalog, Converter, MANIFEST, Pages, Relay, Runner,
    Session, SiteConfig, SystemFont, Tabs, TabsConfig, Trust, scan,
};

use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// La fenêtre capturée, en points : assez haute pour la page entière.
const SCREEN: [f32; 2] = [1200.0, 1500.0];
/// Où `just capture` dépose l'image de l'onglet de la page Montage.
const PANEL: &str = "../../target/captures/extensions-panneau.png";
/// Où `just capture` dépose l'image de Réglages.
const SETTINGS: &str = "../../target/captures/extensions-reglages.png";
/// Où `just capture` dépose Réglages après Recharger (SV-498), en 1280 × 720.
const RELOADED: &str = "../../target/captures/extensions-recharger.png";

/// Le manifeste de l'extension activée.
const MARKER: &str = "name = \"marqueur\"\ntitle = \"Marqueur\"\nversion = \"0.1.0\"\n\
                      description = \"Pose un marqueur à la tête de lecture.\"\n\
                      command = [\"python3\", \"main.py\"]\n";

/// Un gestionnaire de fichiers qui ne montre rien.
#[derive(Debug)]
struct Nowhere;

impl svarog_review::Reveal for Nowhere {
    fn reveal(&self, _folder: &Path) -> std::io::Result<()> {
        Ok(())
    }
}

/// Personne ne réveille la fenêtre : le harnais dessine quand on le lui dit.
struct Nobody;

impl svarog_review::Wake for Nobody {
    fn wake(&self) {}
}

/// Le dossier d'extensions de `site` : `marqueur`, valide, et
/// `brouillon`, dont le nom n'est pas celui de son dossier ; la confiance
/// qui active la première.
fn extensions(site: &Site) -> Result<(PathBuf, Trust), Box<dyn StdError>> {
    let root = site.dir.join("extensions");
    for (folder, text) in [("marqueur", MARKER), ("brouillon", MARKER)] {
        fs::create_dir_all(root.join(folder))?;
        fs::write(root.join(folder).join(MANIFEST), text)?;
    }
    let mut trust = Trust::default();
    for found in scan(&root) {
        trust.set(&found, true);
    }
    Ok((root, trust))
}

/// Les onglets, leur catalogue d'extensions sur `root` et `trust`.
pub(super) fn tabs(
    runtime: &Bounded,
    root: PathBuf,
    trust: Trust,
) -> Result<Tabs, Box<dyn StdError>> {
    let handle = runtime.runtime()?.handle().clone();
    let relay = Relay::new(
        handle,
        Arc::new(svarog_review::BufferHttps::new()),
        Arc::new(Nobody),
        || 0,
    );
    let pages = Pages {
        accounts: Accounts::new(
            relay.clone(),
            Arc::new(svarog_review::SiteHttps::new()),
            SiteConfig::default(),
        ),
        analytics: Analytics::new(BufferKeys::default(), relay),
        converter: Converter::new(
            Runner::new("/nonexistent/yt-dlp".into(), std::env::temp_dir()),
            Arc::new(Nowhere),
        ),
        extensions: Catalog::new(root, trust),
        stash: Box::new(super::capture_tabs::Forgets),
        places: svarog_review::Places::default(),
    };
    Ok(Tabs::new(TabsConfig::default(), pages))
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extensions_settings_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-extensions")?;
    let (root, trust) = extensions(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |_| None);
    };
    let mut harness = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone())
        .build_ui_state(show, tabs(&runtime, root, trust)?);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    harness.step();
    harness.get_by_label("Réglages").click();
    for _ in 0..4 {
        harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(SETTINGS);
    painter.paint(&harness).save(&path)?;
    harness.set_size(vec2(1280.0, 720.0));
    harness.get_by_label("Recharger").scroll_to_me();
    harness.run_steps(32);
    harness.get_by_label("Recharger").click();
    for _ in 0..4 {
        harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(RELOADED);
    painter.paint(&harness).save(&path)?;
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extensions_tab_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-onglet-extensions")?;
    if !montage::write(&site, "capture-onglet-extensions")? {
        return Ok(());
    }
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples/extensions");
    let session = Session {
        server: String::new(),
        token: None,
        project: String::new(),
    };
    let wake: Arc<dyn svarog_review::Wake> = Arc::new(Nobody);
    let journals = site.dir.join("journaux");
    let marker = super::example::only(&examples, "marqueur");
    let bench = Bench::start(
        runtime.runtime()?.handle(),
        marker,
        &journals,
        (session, wake),
    );
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.extend(bench);
    shown.harness.step();
    // L'onglet est le dernier d'une ligne qui défile (SV-450 y a ajouté
    // Contrôle) : hors de la vue, un clic en son milieu tombe à côté.
    shown.harness.get_by_label("Extensions").scroll_to_me();
    // Le défilement s'anime sur quelques images.
    shown.harness.run_steps(32);
    shown.harness.get_by_label("Extensions").click();
    // L'extension ne réveille personne (`Nobody`) : seules des images
    // montrent qu'elle est prête, jamais un réveil du serveur.
    shown.until(|shown| shown.shows("Poser un marqueur"))?;
    for _ in 0..4 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PANEL);
    painter.paint(&shown.harness).save(&path)?;
    Ok(())
}
