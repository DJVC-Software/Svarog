//! « Ajouter un dossier… » sous Bruitages (SV-489), depuis la fenêtre
//! attachée : un nom tapé, le dossier que le sélecteur rend, et ses sons
//! rangés sous ce nom, montrés dans la catégorie ; et l'image du panneau,
//! que `just capture` écrit.
//!
//! Le sélecteur est un script qui écrit le chemin du dossier, à la place
//! de zenity, comme dans les épreuves des imports de l'Analyse. Les sons
//! sont tirés de `lavfi` par ffmpeg, un la entouré de silence.

use std::error::Error as StdError;
use std::fs;
use std::os::unix::fs::PermissionsExt;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::paint::Painter;
use super::shelf::{effects_shown, shelved};
use super::shown::Shown;
use super::{Bounded, Site, TestResult};

/// Où `just capture` dépose l'image du rangement d'un dossier.
const PICTURE: &str = "../../target/captures/bibliotheque-dossier.png";

/// Un la d'une demi-seconde entre une seconde de silence avant et une
/// après, écrit en `path`.
fn padded(path: &Path) -> TestResult {
    let source = "aevalsrc='if(between(t,1,1.5),0.5*sin(2*PI*440*t),0)':s=48000:d=3";
    let status = Command::new("ffmpeg")
        .args(["-y", "-v", "error", "-f", "lavfi", "-i", source])
        .arg(path)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg : {status}").into());
    }
    Ok(())
}

/// Le dossier `pack` du site, deux sons et une note, et le faux
/// sélecteur qui le rend.
fn pack(site: &Site) -> Result<PathBuf, Box<dyn StdError>> {
    let pack = site.dir.join("pack");
    fs::create_dir_all(&pack)?;
    padded(&pack.join("Porte Bois.wav"))?;
    padded(&pack.join("Grincement.flac"))?;
    fs::write(pack.join("notes.txt"), "pas un son")?;
    let zenity = site.dir.join("zenity");
    fs::write(&zenity, format!("#!/bin/sh\necho '{}'\n", pack.display()))?;
    fs::set_permissions(&zenity, fs::Permissions::from_mode(0o755))?;
    Ok(zenity)
}

/// La catégorie Bruitages montrée, `porte` tapé, et le dossier rangé
/// jusqu'à ce que la ligne le dise ; `None` sans les médias du projet de
/// test.
fn folder_shelved(
    site: &Site,
    runtime: &Bounded,
    font: bool,
) -> Result<Option<(Shown, Painter)>, Box<dyn StdError>> {
    let zenity = pack(site)?;
    let Some((mut shown, painter)) = shelved(site, runtime, &[])? else {
        return Ok(None);
    };
    if font {
        svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
        for _ in 0..3 {
            shown.harness.step();
        }
    }
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.pick_sound_folders_with(zenity);
    effects_shown(&mut shown)?;
    shown_field(&shown)?;
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, "Nom")
        .focus();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, "Nom")
        .type_text("porte");
    shown.harness.step();
    shown.harness.get_by_label("Ajouter un dossier…").click();
    shown.until(|shown| {
        shown
            .harness
            .query_by_label_contains("2 sons rangés sous porte")
            .is_some()
    })?;
    Ok(Some((shown, painter)))
}

/// Vrai si le champ du nom est montré.
fn shown_field(shown: &Shown) -> Result<(), Box<dyn StdError>> {
    shown
        .harness
        .query_by_role_and_label(Role::TextInput, "Nom")
        .map(|_| ())
        .ok_or_else(|| "le champ du nom manque".into())
}

/// LE CRITÈRE de SV-489 dans la fenêtre : le dossier choisi est rangé sous
/// le nom tapé, ses deux sons montrés sous ce nom, la note refusée et dite.
///
/// Les mutations qu'il tue : le choix du sélecteur jamais rangé ; la liste
/// pas relue après le rangement ; le refus tu.
#[test]
fn a_chosen_folder_is_shelved_under_the_typed_name() -> TestResult {
    let site = Site::new("bibliotheque-dossier")?;
    let runtime = Bounded::new()?;
    let Some((mut shown, _)) = folder_shelved(&site, &runtime, false)? else {
        return Ok(());
    };
    shown.until(|shown| shown.shows("porte-002-porte-bois"))?;
    assert!(shown.shows("porte-001-grincement"), "une variante manque");
    let refused = shown.harness.query_by_label_contains("notes.txt");
    assert!(refused.is_some(), "le refus de la note n'est pas dit");
    let library = site
        .root
        .join("bibliotheque")
        .join("Bruitages")
        .join("porte");
    assert_eq!(fs::read_dir(library)?.count(), 2);
    Ok(())
}

/// Le panneau des bruitages après le rangement d'un dossier.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_shelved_folder_is_written_as_a_picture() -> TestResult {
    let site = Site::new("capture-bibliotheque-dossier")?;
    let runtime = Bounded::new()?;
    let Some((mut shown, painter)) = folder_shelved(&site, &runtime, true)? else {
        return Ok(());
    };
    shown.until(|shown| shown.shows("porte-002-porte-bois"))?;
    // Le panneau défile jusqu'aux variantes rangées, en bas de la liste.
    shown
        .harness
        .get_by_label("porte-002-porte-bois")
        .scroll_to_me();
    for _ in 0..3 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}
