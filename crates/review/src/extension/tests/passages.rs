//! Des transitions apportées par une extension (SV-552) :
//! `provides = ["transition"]` et ses `[[transitions]]`, jugées avec le
//! manifeste ; un nom d'`xfade` hors de la liste blanche refuse le
//! manifeste entier. Et le vrai paquet Transitions+, tel que le dépôt le
//! livre, offert par les extensions actives.

use std::fs;

use super::scratch::Dir;
use crate::extension::{Manifest, ManifestError, Offers, scan};
use svarog_timeline::{EffectToken, ExtensionTransition};

/// Une extension de transitions sans commande, aux transitions `rest`.
fn written(rest: &str) -> String {
    format!(
        "name = \"plus\"\ntitle = \"Plus\"\nversion = \"1\"\nprovides = [\"transition\"]\n{rest}"
    )
}

/// Une transition `id` rendue par la forme `xfade`.
fn passage(id: &str, xfade: &str) -> String {
    format!("[[transitions]]\nid = \"{id}\"\ntitle = \"Titre\"\nxfade = \"{xfade}\"\n")
}

/// Le refus du manifeste `text`, en clair ; « accepté » s'il passe.
fn verdict(text: &str) -> String {
    Manifest::parse(text, "plus").map_or_else(|error| error.to_string(), |_| "accepté".into())
}

#[test]
fn an_extension_of_transitions_alone_needs_no_command() -> Result<(), ManifestError> {
    let manifest = Manifest::parse(&written(&passage("vent", "hlwind")), "plus")?;
    assert!(manifest.command.is_empty());
    assert!(!manifest.tools);
    let shapes: Vec<&str> = manifest.transitions.iter().map(|t| t.xfade).collect();
    assert_eq!(shapes, ["hlwind"]);
    Ok(())
}

#[test]
fn a_shape_outside_the_white_list_refuses_the_manifest() {
    for xfade in [
        "custom",
        "blend",
        "hlwind:expr=1",
        "hlwind;movie=a",
        "HLWIND",
    ] {
        let said = verdict(&written(&passage("vent", xfade)));
        assert!(
            said.contains("n'est pas une forme d'xfade admise"),
            "{xfade} : {said}"
        );
    }
    let expression =
        written("[[transitions]]\nid = \"a\"\ntitle = \"A\"\nxfade = \"fade\"\nexpr = \"A\"\n");
    assert!(
        verdict(&expression).contains("expr"),
        "{}",
        verdict(&expression)
    );
}

#[test]
fn provides_transition_and_its_section_go_together() {
    assert!(verdict(&written("")).starts_with("provides"));
    let twice = written(&format!(
        "{}{}",
        passage("a", "fade"),
        passage("a", "radial")
    ));
    assert_eq!(verdict(&twice), ManifestError::Transitions.to_string());
}

#[test]
fn the_package_of_the_repository_offers_its_transitions_under_its_title()
-> Result<(), Box<dyn std::error::Error>> {
    let dir = Dir::new("passages-paquet")?;
    let root = env!("CARGO_MANIFEST_DIR");
    let manifest = format!("{root}/../../examples/extensions/transitions-plus/extension.toml");
    fs::create_dir_all(dir.join("transitions-plus"))?;
    fs::copy(manifest, dir.join("transitions-plus/extension.toml"))?;
    let offers = Offers::of(&scan(&dir.0));
    assert_eq!(offers.passages().len(), 35);
    assert!(
        offers
            .passages()
            .iter()
            .all(|offer| offer.owner == "Transitions+")
    );
    let placed = ExtensionTransition {
        extension: EffectToken::new("transitions-plus")?,
        transition: EffectToken::new("diagonale-haut-gauche")?,
    };
    let found = offers.passage(&placed).map(|offer| offer.transition.xfade);
    assert_eq!(found, Some("diagbr"));
    Ok(())
}
