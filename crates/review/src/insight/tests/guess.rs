//! Les règles d'indices sur un jeu de textes, en français et en anglais.

use crate::insight::catalog::Catalog;
use crate::insight::guess::{Said, guess};
use crate::insight::labels::{Axis, Tags};

type TestResult = Result<(), Box<dyn std::error::Error>>;

fn guessed(text: &str, niche: Option<&str>) -> Result<Tags, Box<dyn std::error::Error>> {
    let catalog = Catalog::shipped()?;
    Ok(guess(&catalog, niche, &Said { text, opening: "" }))
}

fn hook(text: &str) -> Result<Option<String>, Box<dyn std::error::Error>> {
    Ok(guessed(text, None)?.get(Axis::Hook).cloned())
}

#[test]
fn the_opening_line_tells_the_hook() -> TestResult {
    let cases = [
        ("Pourquoi tes pâtes collent toujours ?", "question"),
        ("Why do your noodles always stick?", "question"),
        ("Arrête de laver ton riz comme ça", "stop-doing"),
        ("POV : tu es le seul à réparer l'imprimante", "pov"),
        ("Si tu travailles de nuit, c'est pour toi", "callout"),
        ("Le jour où j'ai tout perdu en bourse", "personal-story"),
        ("Attention : ton mot de passe est en vente", "warning"),
        ("Quand ton chef t'appelle un vendredi à 17 h 59", "scenario"),
    ];
    for (text, expected) in cases {
        assert_eq!(hook(text)?.as_deref(), Some(expected), "{text}");
    }
    Ok(())
}

#[test]
fn a_word_is_never_found_inside_another() -> TestResult {
    let tags = guessed("Un stop au feu rouge, rien de plus.", None)?;
    assert_ne!(tags.get(Axis::Format).map(String::as_str), Some("top-list"));
    Ok(())
}

#[test]
fn a_plain_sentence_is_guessed_nothing() -> TestResult {
    assert_eq!(guessed("Belle journée au parc.", None)?, Tags::default());
    Ok(())
}

#[test]
fn the_whole_text_tells_the_call_to_action_and_the_format() -> TestResult {
    let text = "Tuto : comment faire un nœud en 3 étapes\nAbonne-toi pour la partie 2 et dis-moi en commentaire 👇";
    let tags = guessed(text, None)?;
    assert_eq!(tags.get(Axis::Format).map(String::as_str), Some("tutorial"));
    assert_eq!(tags.get(Axis::Cta).map(String::as_str), Some("comment"));
    Ok(())
}

#[test]
fn the_niche_brings_its_topics_and_its_own_hooks() -> TestResult {
    let text = "J'ai mis 100 € par mois en ETF pendant 10 ans";
    let tags = guessed(text, Some("finance"))?;
    assert_eq!(tags.get(Axis::Topic).map(String::as_str), Some("investing"));
    assert_eq!(
        guessed(text, None)?.get(Axis::Topic),
        None,
        "sans niche, pas de sujet"
    );
    let grwm = guessed("GRWM pour un premier rendez-vous", Some("beauty-fashion"))?;
    assert_eq!(
        grwm.get(Axis::Hook).map(String::as_str),
        Some("beauty-get-ready")
    );
    Ok(())
}

#[test]
fn the_video_opening_counts_for_the_hook() -> TestResult {
    let catalog = Catalog::shipped()?;
    let said = Said {
        text: "Recette du jour",
        opening: "Arrête de rater tes crêpes",
    };
    let tags = guess(&catalog, None, &said);
    assert_eq!(tags.get(Axis::Hook).map(String::as_str), Some("stop-doing"));
    Ok(())
}
