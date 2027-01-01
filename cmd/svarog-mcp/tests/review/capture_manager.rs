//! Les images du gestionnaire d'extensions de Réglages (SV-511) : la carte
//! avec ses extensions installées et leur provenance, puis la question
//! d'activation, celle d'un nom pris, et celle de la désinstallation, en
//! 1280 × 720 ; et l'onglet « Catalogue » des paquets (SV-529), servi par
//! un serveur local. Ce que `just capture` écrit dans `target/captures/`.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{
    Catalog, ExtensionSource, Git, Installer, MANIFEST, Packages, ServedPackages, SystemFont, Tabs,
    Trust, pack_packages, scan,
};

use super::capture_extensions::tabs;
use super::paint::Painter;
use super::{Bounded, Site};

const WHOLE: &str = "../../target/captures/extensions-gestionnaire.png";
const SMALL: &str = "../../target/captures/extensions-gestionnaire-1280.png";
const ACTIVATE: &str = "../../target/captures/extensions-activer.png";
const REPLACE: &str = "../../target/captures/extensions-remplacer.png";
const REMOVE: &str = "../../target/captures/extensions-desinstaller.png";
const SHOP: &str = "../../target/captures/extensions-catalogue.png";
const SHOP_BELOW: &str = "../../target/captures/extensions-catalogue-bas.png";

/// L'exemple `name` du dépôt, à installer depuis son dossier : les
/// exemples ne sont plus dans le binaire (SV-529).
fn example(name: &str) -> ExtensionSource {
    ExtensionSource::Folder(
        Path::new(env!("CARGO_MANIFEST_DIR"))
            .join("../../examples/extensions")
            .join(name),
    )
}

/// Le dossier d'extensions de `site` : Graphes, Marqueur et Plans
/// installés depuis leur dossier, Marqueur activé, et un brouillon posé à
/// la main, refusé. Graphes montre ce que la ligne d'un générateur dit de
/// qui le lance (SV-518).
fn installed(site: &Site) -> Result<(std::path::PathBuf, Trust), Box<dyn StdError>> {
    let root = site.dir.join("extensions");
    let installer = Installer::new(root.clone(), Arc::new(Git::system()));
    for name in ["graphes", "marqueur", "plans"] {
        installer.install(&example(name), false)?;
    }
    fs::create_dir_all(root.join("brouillon"))?;
    fs::write(
        root.join("brouillon").join(MANIFEST),
        "name = \"Brouillon\"\ntitle = \"B\"\nversion = \"0\"\ncommand = [\"b\"]\n",
    )?;
    let mut trust = Trust::default();
    for found in scan(&root)
        .iter()
        .filter(|found| found.folder == "marqueur")
    {
        trust.set(found, true);
    }
    Ok((root, trust))
}

fn save(
    painter: &Painter,
    harness: &Harness<'_, Tabs>,
    path: &str,
) -> Result<(), Box<dyn StdError>> {
    painter
        .paint(harness)
        .save(&Path::new(env!("CARGO_MANIFEST_DIR")).join(path))
}

/// `label` amené dans la vue, le défilement fini.
fn shown_at(harness: &mut Harness<'_, Tabs>, label: &str) {
    harness.get_by_label(label).scroll_to_me();
    harness.run_steps(32);
}

/// Des images jusqu'à ce que `label` paraisse : l'installation tourne
/// dans un fil.
fn until_shown(harness: &mut Harness<'_, Tabs>, label: &str) -> Result<(), Box<dyn StdError>> {
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.query_by_label_contains(label).is_none() {
        if Instant::now() > deadline {
            return Err(format!("« {label} » jamais montré").into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    harness.run_steps(4);
    Ok(())
}

/// La question d'activation de Plans, puis Annuler.
fn activation(harness: &mut Harness<'_, Tabs>, painter: &Painter) -> Result<(), Box<dyn StdError>> {
    let plans = harness.get_by_role_and_label(Role::CheckBox, "Plans 0.1.0");
    plans.scroll_to_me();
    harness.run_steps(32);
    harness
        .get_by_role_and_label(Role::CheckBox, "Plans 0.1.0")
        .click();
    harness.run_steps(4);
    shown_at(harness, "Activer « Plans » ?");
    save(painter, harness, ACTIVATE)?;
    shown_at(harness, "Annuler");
    harness.get_by_label("Annuler").click();
    harness.run_steps(4);
    Ok(())
}

/// Une copie de Marqueur installée par-dessus : la question d'un nom
/// pris, puis Annuler.
fn replacement(
    harness: &mut Harness<'_, Tabs>,
    painter: &Painter,
    site: &Site,
) -> Result<(), Box<dyn StdError>> {
    let copy = site.dir.join("copie-marqueur");
    Installer::new(copy.clone(), Arc::new(Git::system())).install(&example("marqueur"), false)?;
    harness.get_by_role(Role::TextInput).scroll_to_me();
    harness.run_steps(32);
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    let typed = copy.join("marqueur").display().to_string();
    harness.get_by_role(Role::TextInput).type_text(&typed);
    harness.run_steps(4);
    harness.get_by_label("Installer").click();
    until_shown(harness, "La remplacer ?")?;
    shown_at(harness, "Installer une extension");
    save(painter, harness, REPLACE)?;
    shown_at(harness, "Annuler");
    harness.get_by_label("Annuler").click();
    harness.run_steps(4);
    Ok(())
}

/// La question de la désinstallation de Plans, la quatrième ligne.
fn removal(harness: &mut Harness<'_, Tabs>, painter: &Painter) -> Result<(), Box<dyn StdError>> {
    let fourth = || "pas de quatrième Désinstaller…";
    harness
        .get_all_by_label("Désinstaller…")
        .nth(3)
        .ok_or_else(fourth)?
        .scroll_to_me();
    harness.run_steps(32);
    harness
        .get_all_by_label("Désinstaller…")
        .nth(3)
        .ok_or_else(fourth)?
        .click();
    harness.run_steps(4);
    shown_at(harness, "Désinstaller « Plans » ?");
    save(painter, harness, REMOVE)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_extension_manager_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-gestionnaire")?;
    let (root, trust) = installed(&site)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| tabs.show(ui, |_| None);
    let mut harness = Harness::builder()
        .with_size(vec2(1200.0, 1500.0))
        .renderer(painter.clone())
        .build_ui_state(show, tabs(&runtime, Catalog::new(root, trust))?);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    harness.step();
    harness.get_by_label("Réglages").click();
    harness.run_steps(4);
    shown_at(&mut harness, "Installer une extension");
    save(&painter, &harness, WHOLE)?;
    harness.set_size(vec2(1280.0, 720.0));
    shown_at(&mut harness, "Installer une extension");
    save(&painter, &harness, SMALL)?;
    activation(&mut harness, &painter)?;
    replacement(&mut harness, &painter, &site)?;
    removal(&mut harness, &painter)
}

/// Les exemples emballés comme `just paquets` le fait, et servis en local.
fn catalogue(site: &Site) -> Result<(ServedPackages, String), Box<dyn StdError>> {
    let repository = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
    let packed = pack_packages(
        &repository.join("examples/extensions"),
        &repository.join("packages/sources.toml"),
        &site.dir.join("paquets"),
    )?;
    let served = ServedPackages::new()?;
    let index = served.publish(&packed)?;
    Ok((served, index))
}

/// L'onglet « Catalogue », Marqueur et Plans installés, celui-ci dans une
/// version plus ancienne que celle du catalogue : le haut, puis le bas,
/// en 1280 × 720.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_package_catalogue_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-catalogue")?;
    let (_served, index) = catalogue(&site)?;
    let root = site.dir.join("extensions");
    let installer = Installer::new(root.clone(), Arc::new(Git::system()));
    installer.install(&example("marqueur"), false)?;
    installer.install(&example("plans"), false)?;
    let manifest = root.join("plans").join(MANIFEST);
    fs::write(
        &manifest,
        fs::read_to_string(&manifest)?.replace("0.1.0", "0.0.9"),
    )?;
    let extensions = Catalog::new(root, Trust::default()).with_packages(Packages::new(index));
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| tabs.show(ui, |_| None);
    let mut harness = Harness::builder()
        .with_size(vec2(1280.0, 720.0))
        .renderer(painter.clone())
        .build_ui_state(show, tabs(&runtime, extensions)?);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    harness.step();
    harness.get_by_label("Réglages").click();
    harness.run_steps(4);
    shown_at(&mut harness, "Catalogue");
    harness.get_by_label("Catalogue").click();
    until_shown(&mut harness, "Marqueur 0.1.0")?;
    shown_at(&mut harness, "Relire le catalogue");
    save(&painter, &harness, SHOP)?;
    shown_at(&mut harness, "Carnet 0.1.0");
    save(&painter, &harness, SHOP_BELOW)
}
