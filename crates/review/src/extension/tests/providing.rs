//! Ce qu'une extension fournit (SV-498) : des outils au montage, un
//! connecteur de publication, ou les deux ; la fiche du connecteur jugée
//! avec le manifeste.

use crate::extension::{Manifest, ManifestError};

/// Un manifeste valide, suivi de `rest`.
fn written(rest: &str) -> String {
    format!(
        "name = \"carnet\"\ntitle = \"Carnet\"\nversion = \"1\"\ncommand = [\"carnet\"]\n{rest}"
    )
}

/// Une fiche valide, suivie de `extra`.
fn section(extra: &str) -> String {
    format!(
        "[connector]\nname = \"Carnet\"\nglyph = \"C\"\ncolor = \"#3366cc\"\n\
         can = [\"accounts\", \"publish\"]\n{extra}"
    )
}

/// La mutation qu'il tue : une extension d'avant SV-498, sans `provides`,
/// qui ne serait plus lancée dans le projet.
#[test]
fn without_provides_an_extension_gives_tools_and_no_connector() -> Result<(), ManifestError> {
    let manifest = Manifest::parse(&written(""), "carnet")?;
    assert!(manifest.tools);
    assert_eq!(manifest.connector, None);
    Ok(())
}

#[test]
fn a_connector_and_tools_are_read_together() -> Result<(), ManifestError> {
    let rest = format!("provides = [\"tools\", \"connector\"]\n{}", section(""));
    let manifest = Manifest::parse(&written(&rest), "carnet")?;
    assert!(manifest.tools);
    let socket = manifest.connector.ok_or(ManifestError::Provides)?;
    assert_eq!((socket.glyph, socket.color), ('C', [0x33, 0x66, 0xcc]));
    assert_eq!(socket.can, ["accounts", "publish"]);
    Ok(())
}

/// Les mutations qu'il tue : un connecteur promis sans fiche, ou une
/// fiche branchée sans que `provides` le dise ; un `provides` inconnu
/// ignoré.
#[test]
fn provides_and_the_connector_section_go_together() {
    let cases = [
        "provides = [\"connector\"]\n".to_owned(),
        format!("provides = [\"tools\"]\n{}", section("")),
        "provides = [\"filtres\"]\n".to_owned(),
        "provides = []\n".to_owned(),
    ];
    for rest in cases {
        let refused = Manifest::parse(&written(&rest), "carnet");
        assert_eq!(refused, Err(ManifestError::Provides), "{rest}");
    }
}

/// La mutation qu'il tue : une capacité inconnue, une teinte mal écrite
/// ou un logo de plusieurs lettres que la fenêtre dessinerait mal.
#[test]
fn a_card_with_an_unknown_capability_or_a_bad_logo_is_refused() {
    let cases = [
        ("can = [\"accounts\", \"teleport\"]", "connector.can"),
        ("color = \"bleu\"", "connector.color"),
        ("glyph = \"CA\"", "connector.glyph"),
    ];
    for (changed, field) in cases {
        let key = changed.split(' ').next().unwrap_or_default();
        let text = section("")
            .lines()
            .map(|line| if line.starts_with(key) { changed } else { line })
            .collect::<Vec<_>>()
            .join("\n");
        let rest = format!("provides = [\"connector\"]\n{text}\n");
        let refused = Manifest::parse(&written(&rest), "carnet");
        assert_eq!(refused, Err(ManifestError::Field(field)), "{changed}");
    }
}

/// Un panneau valide, à `place`.
fn panel(place: &str) -> String {
    format!("[panel]\ntitle = \"Plans\"\nglyph = \"P\"\ncolor = \"#3a7bd5\"\nplace = \"{place}\"\n")
}

/// LE CRITÈRE : un onglet ou une carte se déclare, titre, lettre, teinte
/// et emplacement ; une extension qui ne fournit qu'un panneau n'offre
/// aucun formulaire.
#[test]
fn a_tab_or_a_card_is_declared_with_its_title_letter_and_place() -> Result<(), ManifestError> {
    use crate::extension::Place;
    let tab = format!("provides = [\"panel\"]\n{}", panel("tab"));
    let manifest = Manifest::parse(&written(&tab), "carnet")?;
    let pane = manifest.pane.ok_or(ManifestError::Provides)?;
    assert_eq!(
        (pane.title.as_str(), pane.glyph, pane.place),
        ("Plans", 'P', Place::Tab)
    );
    assert!(!manifest.tools);
    let card = format!("provides = [\"tools\", \"panel\"]\n{}", panel("card"));
    let manifest = Manifest::parse(&written(&card), "carnet")?;
    assert_eq!(manifest.pane.map(|pane| pane.place), Some(Place::Card));
    Ok(())
}

/// Les mutations qu'il tue : un panneau promis sans section, un
/// emplacement inconnu, une pastille faite d'un symbole qu'une police
/// n'a peut-être pas.
#[test]
fn a_panel_without_its_section_or_with_a_bad_place_or_letter_is_refused() {
    let cases = [
        "provides = [\"panel\"]\n".to_owned(),
        format!("provides = [\"panel\"]\n{}", panel("dock")),
        format!(
            "provides = [\"panel\"]\n{}",
            panel("tab").replace("\"P\"", "\"★\"")
        ),
        format!("provides = [\"tools\"]\n{}", panel("tab")),
    ];
    for rest in cases {
        assert!(
            Manifest::parse(&written(&rest), "carnet").is_err(),
            "{rest}"
        );
    }
}
