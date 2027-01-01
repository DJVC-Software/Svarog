//! Le gestionnaire de Réglages › Extensions mené au clic (SV-511) :
//! l'activation qui montre d'abord ce qu'elle approuve, l'installation
//! depuis un dossier tapé, la collision confirmée, la galerie, la mise à
//! jour.

use std::error::Error as StdError;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::scratch::{Dir, write};
use crate::extension::{Catalog, Trust};

type TestResult = Result<(), Box<dyn StdError>>;

/// La section seule, sur le dossier d'extensions `root`.
pub(crate) fn harness(root: std::path::PathBuf, trust: Trust) -> Harness<'static, Catalog> {
    let catalog = Catalog::new(root, trust);
    let mut harness =
        Harness::new_ui_state(|ui, catalog: &mut Catalog| catalog.settings(ui), catalog);
    harness.run();
    harness
}

/// Des images, jusqu'à ce que `label` paraisse : le travail tourne dans
/// un fil.
pub(crate) fn until_shown(harness: &mut Harness<'_, Catalog>, label: &str) -> TestResult {
    let deadline = Instant::now() + Duration::from_secs(10);
    while harness.query_by_label_contains(label).is_none() {
        if Instant::now() > deadline {
            return Err(format!("« {label} » jamais montré").into());
        }
        std::thread::sleep(Duration::from_millis(10));
        harness.step();
    }
    harness.run();
    Ok(())
}

fn type_source(harness: &mut Harness<'_, Catalog>, text: &str) {
    harness.get_by_role(Role::TextInput).focus();
    harness.step();
    harness.get_by_role(Role::TextInput).type_text(text);
    harness.run();
}

/// LE CRITÈRE : cocher n'active pas ; la question montre ce que
/// l'extension apporte, sa commande, sa provenance et ses droits, et
/// Annuler la laisse éteinte.
#[test]
fn ticking_shows_what_is_approved_before_activating() -> TestResult {
    let site = Dir::new("question")?;
    write(&site.join("extensions/essai"), "essai", "1.0")?;
    let mut harness = harness(site.join("extensions"), Trust::default());
    harness.get_by_label("Essai essai 1.0").click();
    harness.run();
    assert!(
        harness.state().actives().is_empty(),
        "activée sans confirmer"
    );
    for shown in [
        "Activer « Essai essai » ?",
        "Fournit : outils de montage",
        "Provenance : posée à la main dans le dossier",
    ] {
        assert!(
            harness.query_all_by_label(shown).count() >= 1,
            "{shown} absent"
        );
    }
    assert!(
        harness
            .query_by_label_contains("Elle tournera avec tes droits")
            .is_some()
    );
    harness.get_by_label("Annuler").click();
    harness.run();
    assert!(harness.state().actives().is_empty());
    assert!(harness.query_by_label("Activer").is_none());
    Ok(())
}

/// LE CRITÈRE : un dossier tapé s'installe désactivé ; le même nom
/// réinstallé demande s'il faut remplacer, et le remplaçant arrive
/// désactivé même si l'ancien était actif.
#[test]
fn a_typed_folder_installs_and_a_taken_name_is_confirmed() -> TestResult {
    let site = Dir::new("taper")?;
    let source = site.join("source");
    write(&source, "essai", "1.0")?;
    let mut harness = harness(site.join("extensions"), Trust::default());
    type_source(&mut harness, &source.display().to_string());
    harness.get_by_label("Installer").click();
    until_shown(&mut harness, "installée, désactivée")?;
    assert!(harness.query_by_label("Essai essai 1.0").is_some());
    assert!(harness.state().actives().is_empty());
    harness.get_by_label("Essai essai 1.0").click();
    harness.run();
    harness.get_by_label("Activer").click();
    harness.run();
    write(&source, "essai", "2.0")?;
    harness.get_by_label("Installer").click();
    until_shown(&mut harness, "La remplacer ?")?;
    assert!(
        harness.query_by_label("Essai essai 1.0").is_some(),
        "remplacée sans confirmer"
    );
    assert_eq!(harness.state().actives().len(), 1);
    harness.get_by_label("Remplacer").click();
    until_shown(&mut harness, "Essai essai 2.0")?;
    let catalog = harness.state_mut();
    assert!(catalog.actives().is_empty(), "le remplaçant est actif");
    assert!(
        catalog.take_trust().is_some(),
        "la confiance oubliée n'est pas à écrire"
    );
    Ok(())
}

/// LE CRITÈRE : un exemple de la galerie s'installe en un clic, puis se
/// dit installé.
#[test]
fn an_example_of_the_gallery_installs_in_one_click() -> TestResult {
    let site = Dir::new("galerie")?;
    let mut harness = harness(site.join("extensions"), Trust::default());
    assert_eq!(harness.query_all_by_label("Installer l'exemple").count(), 7);
    harness
        .get_all_by_label("Installer l'exemple")
        .nth(2)
        .ok_or("pas de troisième exemple")?
        .click();
    until_shown(&mut harness, "« Marqueur » 0.1.0 installée")?;
    assert_eq!(harness.query_all_by_label("Installé").count(), 1);
    assert!(site.join("extensions/marqueur/main.py").is_file());
    assert!(harness.state().actives().is_empty());
    Ok(())
}

/// LE CRITÈRE : Mettre à jour relit la source enregistrée ; une
/// extension posée à la main n'a pas de quoi l'être.
#[test]
fn update_rereads_the_recorded_source() -> TestResult {
    let site = Dir::new("mettre-a-jour")?;
    let source = site.join("source");
    write(&source, "essai", "1.0")?;
    let mut harness = harness(site.join("extensions"), Trust::default());
    type_source(&mut harness, &source.display().to_string());
    harness.get_by_label("Installer").click();
    until_shown(&mut harness, "installée, désactivée")?;
    write(&source, "essai", "1.1")?;
    harness.get_by_label("Mettre à jour").click();
    until_shown(&mut harness, "est en 1.1")?;
    assert!(harness.query_by_label("Essai essai 1.1").is_some());
    Ok(())
}

/// La mutation qu'elle tue : une adresse refusée partie quand même dans
/// un fil, ou tue.
#[test]
fn a_refused_address_is_said_next_to_the_field() -> TestResult {
    let site = Dir::new("adresse")?;
    let mut harness = harness(site.join("extensions"), Trust::default());
    type_source(&mut harness, "file:///tmp/depot");
    harness.get_by_label("Installer").click();
    harness.run();
    assert!(
        harness
            .query_by_label_contains("seules https:// et git@")
            .is_some()
    );
    assert!(
        super::scratch::listed(&site.join("extensions")).map_or(true, |listed| listed.is_empty())
    );
    Ok(())
}

/// LE CRITÈRE de SV-518 : la ligne d'une extension de générateurs dit,
/// sans rien ouvrir, que le serveur la lancera à la demande d'une recette.
#[test]
fn a_generator_row_says_the_server_launches_it_for_a_recipe() -> TestResult {
    let site = Dir::new("ligne-generateur")?;
    let root = site.join("extensions");
    std::fs::create_dir_all(&root)?;
    let said = "que le serveur de Svarog lance à la demande d'une recette";
    // La galerie le dit déjà de ses exemples de générateurs : la ligne
    // de l'extension posée s'y ajoute.
    let gallery = harness(root.clone(), Trust::default())
        .query_all_by_label_contains(said)
        .count();
    let folder = root.join("graphes");
    std::fs::create_dir_all(&folder)?;
    let example = std::path::Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../examples/extensions/graphes/extension.toml");
    std::fs::copy(example, folder.join("extension.toml"))?;
    let harness = harness(root, Trust::default());
    assert!(harness.query_by_label_contains("Activer « ").is_none());
    assert_eq!(
        harness.query_all_by_label_contains(said).count(),
        gallery + 1
    );
    Ok(())
}
