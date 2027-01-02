//! L'onglet « Catalogue » de Réglages › Extensions mené au clic (SV-529),
//! contre le serveur local des épreuves.

use std::error::Error as StdError;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::managing::until_shown;
use super::packages::published;
use super::scratch::Dir;
use crate::extension::{Catalog, Trust};

type TestResult = Result<(), Box<dyn StdError>>;

/// La section sur `site/extensions`, qui lit le catalogue de `installer`.
fn harness(site: &Dir, installer: &crate::extension::Installer) -> Harness<'static, Catalog> {
    let catalog = Catalog::new(site.join("extensions"), Trust::default())
        .with_packages(installer.packages().clone());
    let mut harness =
        Harness::new_ui_state(|ui, catalog: &mut Catalog| catalog.settings(ui), catalog);
    harness.run();
    harness
}

/// LE CRITÈRE : rien ne se lit avant d'ouvrir l'onglet ; ouvert, il montre
/// les paquets par rayon, avec leur taille.
#[test]
fn the_catalogue_is_read_only_when_its_tab_opens() -> TestResult {
    let site = Dir::new("onglet")?;
    let (served, installer) = published(&site)?;
    let mut harness = harness(&site, &installer);
    assert!(served.hits().is_empty(), "lu avant l'ouverture");
    harness.get_by_label("Catalogue").click();
    until_shown(&mut harness, "Marqueur 0.1.0")?;
    assert_eq!(served.hits(), ["/index.json"]);
    for shown in [
        "Montage",
        "Son",
        "Image",
        "Titres",
        "Génération",
        "Diffusion",
    ] {
        assert!(
            harness.query_by_label(shown).is_some(),
            "rayon {shown} absent"
        );
    }
    assert_eq!(harness.query_all_by_label("Installer").count(), 14);
    assert_eq!(
        harness
            .query_all_by_label_contains(" Ko · Fournit : ")
            .count(),
        14
    );
    // Le genre du paquet Transitions+ se dit en français (SV-552).
    assert!(
        harness
            .query_by_label_contains("Fournit : transitions")
            .is_some()
    );
    Ok(())
}

/// LE CRITÈRE : Installer télécharge et installe désactivé ; la ligne se
/// dit installée, puis « Mettre à jour » quand le catalogue annonce plus
/// récent.
#[test]
fn a_package_installs_in_one_click_then_offers_its_update() -> TestResult {
    let site = Dir::new("onglet-installer")?;
    let (served, installer) = published(&site)?;
    let mut harness = harness(&site, &installer);
    harness.get_by_label("Catalogue").click();
    until_shown(&mut harness, "Rétro 0.1.0")?;
    harness
        .get_all_by_label("Installer")
        .nth(2)
        .ok_or("pas de troisième paquet")?
        .click();
    until_shown(&mut harness, "installée, désactivée")?;
    assert_eq!(harness.query_all_by_label("Installé").count(), 1);
    assert!(harness.state().actives().is_empty());
    let mut index = installer.packages().read()?;
    for package in &mut index.packages {
        package.version = "9.0.0".into();
    }
    served.put("/index.json", serde_json::to_vec(&index)?);
    harness.get_by_label("Relire le catalogue").click();
    until_shown(&mut harness, "Mettre à jour")?;
    Ok(())
}

/// LE CRITÈRE : un catalogue injoignable se dit dans l'onglet.
#[test]
fn an_unreachable_catalogue_is_said_in_the_tab() -> TestResult {
    let site = Dir::new("onglet-injoignable")?;
    let port = std::net::TcpListener::bind("127.0.0.1:0")?
        .local_addr()?
        .port();
    let catalog = Catalog::new(site.join("extensions"), Trust::default()).with_packages(
        crate::extension::Packages::new(format!("http://127.0.0.1:{port}/index.json")),
    );
    let mut harness =
        Harness::new_ui_state(|ui, catalog: &mut Catalog| catalog.settings(ui), catalog);
    harness.run();
    harness.get_by_label("Catalogue").click();
    until_shown(&mut harness, "catalogue injoignable")?;
    Ok(())
}
