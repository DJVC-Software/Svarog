//! La section Extensions de Réglages, menée au clic.

use std::error::Error as StdError;
use std::fs;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use crate::extension::{Catalog, MANIFEST, Trust};

const WRITTEN: &str = "name = \"marqueur\"\ntitle = \"Marqueur\"\nversion = \"1\"\n\
                       command = [\"python3\", \"main.py\"]\n";

/// LE CRITÈRE : Réglages liste l'extension avec sa commande exacte, et
/// la case, confirmée par Activer (SV-511), l'active sous l'empreinte que
/// le fichier gardera.
#[test]
fn the_box_of_an_extension_activates_it_and_its_command_is_shown() -> Result<(), Box<dyn StdError>>
{
    let root = std::env::temp_dir().join(format!("svarog-reglages-ext-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&root);
    fs::create_dir_all(root.join("marqueur"))?;
    fs::write(root.join("marqueur").join(MANIFEST), WRITTEN)?;
    let catalog = Catalog::new(root.clone(), Trust::default());
    let mut harness =
        Harness::new_ui_state(|ui, catalog: &mut Catalog| catalog.settings(ui), catalog);
    harness.run();
    for arg in ["python3", "main.py"] {
        assert!(harness.query_by_label(arg).is_some(), "{arg} absent");
    }
    harness.get_by_label("Marqueur 1").click();
    harness.run();
    harness.get_by_label("Activer").click();
    harness.run();
    let catalog = harness.state_mut();
    let written = catalog.take_trust().map(Trust::write).transpose()?;
    let actives = catalog.actives();
    fs::remove_dir_all(&root)?;
    assert_eq!(actives.len(), 1);
    let reread = Trust::read(&written.ok_or("confiance non rendue à écrire")?);
    assert!(reread.active(&actives[0]));
    Ok(())
}

/// LE CRITÈRE : Recharger relit le dossier et rend, une fois, les
/// extensions actives à relancer ; un manifeste modifié depuis son
/// activation n'en est pas (ADR 0019).
///
/// Les mutations qu'il tue : un Recharger qui ne relit pas le dossier, et
/// ne voit pas l'extension qu'on vient d'y déposer ; une relance qui
/// reprendrait un manifeste changé sans qu'on l'ait réactivé ; une
/// demande rendue deux fois, qui relancerait tout à chaque image.
#[test]
fn reload_rereads_the_folder_and_hands_the_actives_over_once() -> Result<(), Box<dyn StdError>> {
    let root = std::env::temp_dir().join(format!("svarog-recharger-ext-{}", std::process::id()));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&root);
    for folder in ["marqueur", "change"] {
        fs::create_dir_all(root.join(folder))?;
        let text = WRITTEN.replace("\"marqueur\"", &format!("\"{folder}\""));
        fs::write(root.join(folder).join(MANIFEST), text)?;
    }
    let mut trust = Trust::default();
    for found in crate::extension::scan(&root) {
        trust.set(&found, true);
    }
    let catalog = Catalog::new(root.clone(), trust);
    let changed = WRITTEN.replace("\"marqueur\"", "\"change\"") + "description = \"autre\"\n";
    fs::write(root.join("change").join(MANIFEST), changed)?;
    fs::create_dir_all(root.join("neuve"))?;
    fs::write(
        root.join("neuve").join(MANIFEST),
        WRITTEN.replace("\"marqueur\"", "\"neuve\""),
    )?;
    let mut harness =
        Harness::new_ui_state(|ui, catalog: &mut Catalog| catalog.settings(ui), catalog);
    harness.run();
    assert_eq!(harness.query_all_by_label("Marqueur 1").count(), 2);
    harness.get_by_label(super::super::settings::RELOAD).click();
    harness.run();
    // Les trois portent le même titre : la neuve se compte.
    let shown_new = harness.query_all_by_label("Marqueur 1").count() == 3;
    let catalog = harness.state_mut();
    let reloaded = catalog.take_reload().ok_or("Recharger non rendu")?;
    let again = catalog.take_reload();
    fs::remove_dir_all(&root)?;
    let names: Vec<&str> = reloaded.iter().map(|found| found.folder.as_str()).collect();
    assert_eq!(names, ["marqueur"]);
    assert!(again.is_none(), "Recharger rendu deux fois");
    assert!(shown_new, "le dossier neuf n'est pas relu");
    Ok(())
}
