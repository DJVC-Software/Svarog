//! L'ouverture d'un montage et les indices du catalogue.

use super::{Cues, Glimpse, Haystack, Opening, guess_by_cues, is_voice_track};
use crate::error::Error;
use crate::fixtures;
use crate::timecode::Timecode;

fn at(num: i64, den: u32) -> Result<Timecode, Error> {
    Timecode::new(num, den)
}

fn cues(words: &[&str], starts: &[&str]) -> Cues {
    Cues {
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        starts: starts.iter().map(|word| (*word).to_owned()).collect(),
        ..Cues::default()
    }
}

#[test]
fn the_texts_before_three_seconds_are_joined_in_their_order() -> Result<(), Error> {
    let glimpse = Glimpse {
        texts: vec![
            (at(2, 1)?, " ensuite "),
            (at(0, 1)?, "Pourquoi ?"),
            (at(1, 1)?, "   "),
            (at(3, 1)?, "trop tard"),
        ],
        ..Glimpse::default()
    };
    assert_eq!(glimpse.opening().text, "Pourquoi ? · ensuite");
    Ok(())
}

#[test]
fn a_voice_is_unknown_without_a_voice_track() -> Result<(), Error> {
    let silent = Glimpse::default();
    assert_eq!(silent.opening().voice, None);
    let late = Glimpse {
        voices: Some(vec![(at(3, 1)?, at(2, 1)?)]),
        ..Glimpse::default()
    };
    assert_eq!(late.opening().voice, Some(false));
    let early = Glimpse {
        voices: Some(vec![(at(5, 2)?, at(1, 1)?)]),
        ..Glimpse::default()
    };
    assert_eq!(early.opening().voice, Some(true));
    Ok(())
}

#[test]
fn a_cut_falls_after_the_first_twentieth_and_before_three_seconds() -> Result<(), Error> {
    let shots = |starts: Vec<Timecode>| Glimpse {
        shots: starts,
        ..Glimpse::default()
    };
    assert!(!shots(vec![at(1, 25)?, at(3, 1)?]).opening().cut);
    assert!(shots(vec![at(0, 1)?, at(1, 20)?]).opening().cut);
    Ok(())
}

#[test]
fn a_timeline_is_read_by_the_same_rules() -> Result<(), Box<dyn std::error::Error>> {
    let mut timeline = fixtures::multitrack()?;
    let opening = Opening::of(&timeline)?;
    assert_eq!(opening.text, "Titre · Tiers inférieur");
    assert!(opening.cut, "la coupe en 2 s");
    assert_eq!(opening.voice, None, "« A1 » n'est pas une voix");
    let audio = timeline.tracks()[1].id();
    timeline.track_mut(audio).ok_or("piste")?.name = "Voix off".to_owned();
    assert_eq!(Opening::of(&timeline)?.voice, Some(true));
    Ok(())
}

#[test]
fn a_voice_track_is_known_by_its_name() {
    assert!(is_voice_track("Voix"));
    assert!(is_voice_track("VO 2"));
    assert!(is_voice_track("Narration"));
    assert!(!is_voice_track("Musique"));
}

#[test]
fn a_word_counts_one_and_a_start_two() {
    let text = Haystack::new("Arrête de faire ça, c'est une erreur.");
    assert_eq!(text.score(&cues(&["erreur"], &[])), 1);
    assert_eq!(text.score(&cues(&[], &["arrête"])), 2);
    assert_eq!(text.score(&cues(&[], &["arr"])), 0, "un début entier");
}

#[test]
fn a_question_a_number_and_an_emoji_count_one_each() {
    let text = Haystack::new("3 raisons ? 🔥");
    let all = Cues {
        question: true,
        number: true,
        emojis: vec!["🔥".into()],
        ..Cues::default()
    };
    assert_eq!(text.score(&all), 3);
}

#[test]
fn a_cue_that_is_not_a_word_is_found_as_is() {
    let text = Haystack::new("Gagne 40% de temps");
    assert_eq!(text.score(&cues(&["%"], &[])), 1);
}

#[test]
fn hyphens_and_case_do_not_matter() {
    let text = Haystack::new("ABONNE TOI pour la suite");
    assert_eq!(text.score(&cues(&["abonne-toi"], &[])), 1);
}

#[test]
fn the_hook_is_sought_in_the_opening_and_the_first_line_only() {
    let question = cues(&[], &["pourquoi"]);
    let entries = [(&"question", &question)];
    let first = Haystack::opening("", "\nPourquoi ça colle\npuis le reste");
    assert_eq!(guess_by_cues(&entries, &first), Some(&"question"));
    let later = Haystack::opening("Bonjour", "Bonjour\nPourquoi ça colle");
    assert_eq!(
        guess_by_cues(&entries, &later),
        None,
        "la deuxième ligne ne compte pas"
    );
}
