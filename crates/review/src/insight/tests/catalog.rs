//! Le catalogue livré et les niches de l'utilisateur.

use crate::insight::catalog::{Catalog, CatalogError};

type TestResult = Result<(), Box<dyn std::error::Error>>;

#[test]
fn the_shipped_catalog_reads_and_holds_what_the_ticket_asks() -> TestResult {
    let catalog = Catalog::shipped()?;
    assert!(
        catalog.hooks.len() >= 25,
        "{} accroches",
        catalog.hooks.len()
    );
    assert!(
        catalog.formats.len() >= 15,
        "{} formats",
        catalog.formats.len()
    );
    assert!(!catalog.tones.is_empty() && !catalog.ctas.is_empty());
    assert!(!catalog.structures.is_empty());
    let niches: Vec<&str> = catalog
        .niches
        .iter()
        .map(|niche| niche.id.as_str())
        .collect();
    for niche in [
        "humor",
        "tech",
        "education",
        "finance",
        "food",
        "sport",
        "beauty-fashion",
        "music",
        "gaming",
        "animation-3d",
    ] {
        assert!(niches.contains(&niche), "niche {niche} absente");
    }
    Ok(())
}

#[test]
fn every_shipped_entry_has_cues_to_be_guessed_by() -> TestResult {
    let catalog = Catalog::shipped()?;
    let lists = [
        &catalog.hooks,
        &catalog.formats,
        &catalog.tones,
        &catalog.ctas,
        &catalog.structures,
    ];
    for entry in lists.into_iter().flatten() {
        let cues = &entry.cues;
        let any = !cues.words.is_empty() || !cues.starts.is_empty() || !cues.emojis.is_empty();
        assert!(any, "{} sans indice", entry.id);
    }
    Ok(())
}

const USER: &str = r#"
[[niches]]
id = "food"
fr = "Cuisine"
en = "Food"
topics = [{ id = "vegan", fr = "Végane", en = "Vegan", words = ["vegan", "végane"] }]

[[niches]]
id = "pottery"
fr = "Poterie"
en = "Pottery"
topics = [{ id = "wheel", fr = "Tour", en = "Wheel", words = ["tour", "wheel"] }]
"#;

#[test]
fn a_user_file_adds_a_niche_and_completes_a_shipped_one() -> TestResult {
    let catalog = Catalog::shipped()?.with_user(USER)?;
    let food = catalog.niche(Some("food")).ok_or("cuisine absente")?;
    assert!(food.topics.iter().any(|topic| topic.id == "vegan"));
    assert!(
        food.topics.iter().any(|topic| topic.id == "baking"),
        "les sujets livrés restent"
    );
    assert!(catalog.niche(Some("pottery")).is_some());
    Ok(())
}

#[test]
fn a_user_file_that_repeats_an_identifier_is_refused() -> TestResult {
    let shipped = Catalog::shipped()?;
    let twice = r#"
[[hooks]]
id = "question"
fr = { name = "Q", definition = "d", example = "e" }
en = { name = "Q", definition = "d", example = "e" }
"#;
    assert_eq!(
        shipped.with_user(twice),
        Err(CatalogError::Duplicate("question".into()))
    );
    Ok(())
}

#[test]
fn an_entry_without_an_english_example_is_refused() -> TestResult {
    let half = r#"
[[formats]]
id = "nouveau"
fr = { name = "Nouveau", definition = "d", example = "e" }
en = { name = "New", definition = "d", example = "" }
"#;
    let refused = Catalog::shipped()?.with_user(half);
    assert_eq!(refused, Err(CatalogError::Incomplete("nouveau".into())));
    Ok(())
}

#[test]
fn an_unreadable_user_file_is_refused() -> TestResult {
    let refused = Catalog::shipped()?.with_user("[[niches]");
    assert!(matches!(refused, Err(CatalogError::Unreadable(_))));
    Ok(())
}

#[test]
fn the_hooks_of_a_niche_follow_the_common_ones() -> TestResult {
    let catalog = Catalog::shipped()?;
    let common = catalog.hooks_of(None).len();
    let food = catalog.hooks_of(Some("food"));
    assert_eq!(food.len(), common + 1);
    assert_eq!(
        food.last().map(|entry| entry.id.as_str()),
        Some("food-final-dish")
    );
    Ok(())
}
