//! L'étiquetage par l'agent : le lot écrit, le fichier rendu validé
//! contre le catalogue.

use std::collections::HashSet;

use crate::insight::agent::{Item, VERSION, batch, read};
use crate::insight::catalog::Catalog;
use crate::insight::labels::Axis;

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn item<'a>(key: &'a str, text: &'a str) -> Item<'a> {
    Item {
        key,
        network: "tiktok",
        niche: Some("food"),
        at: 1_800_000_000,
        text,
        opening: "Arrête !",
    }
}

#[test]
fn the_batch_lists_the_allowed_identifiers_and_each_post() -> TestResult {
    let catalog = Catalog::shipped()?;
    let text = batch(
        &catalog,
        &[item("p-1", "Ma recette\nen deux lignes")],
        "/cache/etiquettes.json",
    );
    assert!(text.contains("`/cache/etiquettes.json`"));
    assert!(text.contains("question (Question directe)"));
    assert!(text.contains("- **topic**, niche food : quick-recipe (Recette rapide)"));
    assert!(text.contains("### p-1\ntiktok · niche food · "));
    assert!(
        text.contains("Texte : Ma recette en deux lignes"),
        "le texte tient sur une ligne"
    );
    assert!(text.contains("Ouverture : Arrête !"));
    Ok(())
}

#[test]
fn a_long_text_is_cut_in_the_batch() -> TestResult {
    let long = "mot ".repeat(200);
    let text = batch(&Catalog::shipped()?, &[item("p-1", &long)], "e.json");
    let line = text
        .lines()
        .find(|line| line.starts_with("Texte : "))
        .ok_or("sans texte")?;
    assert!(line.chars().count() <= 8 + 300);
    Ok(())
}

#[test]
fn the_reply_keeps_known_identifiers_and_says_the_others() -> TestResult {
    let catalog = Catalog::shipped()?;
    let reply = format!(
        r#"{{"version":{VERSION},"labels":[
        {{"post":"p-1","hook":"question","format":"recette-magique","topic":"quick-recipe"}},
        {{"post":"p-9","hook":"pov"}}]}}"#
    );
    let known: HashSet<&str> = ["p-1"].into();
    let read = read(&catalog, reply.as_bytes(), &known)?;
    let tags = read.tags.get("p-1").ok_or("p-1 absent")?;
    assert_eq!(tags.get(Axis::Hook).map(String::as_str), Some("question"));
    assert_eq!(
        tags.get(Axis::Topic).map(String::as_str),
        Some("quick-recipe")
    );
    assert_eq!(tags.get(Axis::Format), None);
    assert_eq!(
        read.refused,
        [
            "p-1 : format « recette-magique » inconnu",
            "p-9 : post inconnu"
        ]
    );
    Ok(())
}

#[test]
fn a_reply_of_another_version_or_unreadable_is_refused() -> TestResult {
    let catalog = Catalog::shipped()?;
    let known = HashSet::new();
    let other = read(&catalog, br#"{"version":99,"labels":[]}"#, &known);
    assert_eq!(other, Err("version 99 inconnue, 1 attendue".into()));
    assert!(read(&catalog, b"pas du json", &known).is_err());
    Ok(())
}
