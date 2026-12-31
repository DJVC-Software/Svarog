//! Les attaques lues sur des échantillons écrits à la main, et les débuts
//! recalés sur des mots écrits à la main, en centisecondes.

use super::*;

/// `cs` centisecondes de silence puis `loud` de son, à 160 échantillons
/// la centiseconde.
fn audio(parts: &[(usize, f32)]) -> Vec<f32> {
    parts
        .iter()
        .flat_map(|&(cs, level)| std::iter::repeat_n(level, cs * 160))
        .collect()
}

fn word(start: i64, end: i64) -> RawWord {
    RawWord {
        text: "mot".to_owned(),
        span: Span::new(start, end),
        per_mille: 900,
    }
}

fn spans(words: &[RawWord]) -> Vec<(i64, i64)> {
    words
        .iter()
        .map(|word| (word.span.start(), word.span.end()))
        .collect()
}

#[test]
fn sound_after_a_silence_is_an_attack_at_its_centisecond() {
    let samples = audio(&[(50, 0.0), (30, 0.5), (20, 0.0), (40, 0.5)]);
    assert_eq!(attacks(&samples, 160), vec![50, 100]);
}

#[test]
fn a_dip_shorter_than_the_quiet_span_is_not_an_attack() {
    let samples = audio(&[(10, 0.0), (30, 0.5), (2, 0.0), (30, 0.5)]);
    assert_eq!(attacks(&samples, 160), vec![10]);
}

#[test]
fn a_breath_far_below_the_voice_is_not_an_attack() {
    let samples = audio(&[(20, 0.0), (5, 0.01), (20, 0.0), (60, 0.5)]);
    assert_eq!(attacks(&samples, 160), vec![45]);
}

#[test]
fn silence_alone_has_no_attack() {
    assert_eq!(attacks(&audio(&[(100, 0.0)]), 160), Vec::<i64>::new());
}

#[test]
fn a_word_started_in_the_silence_moves_to_its_attack_and_its_neighbour_stops_there() {
    // Le moteur fait commencer le second mot à la fin du premier, dans le
    // silence ; l'attaque est 40 cs plus loin.
    let mut words = vec![word(10, 50), word(50, 120)];
    snap(&mut words, &[10, 90]);
    assert_eq!(spans(&words), vec![(10, 50), (90, 120)]);
}

#[test]
fn a_word_estimated_late_moves_back_and_shortens_the_one_before() {
    let mut words = vec![word(0, 60), word(70, 110)];
    snap(&mut words, &[0, 45]);
    assert_eq!(spans(&words), vec![(0, 45), (45, 110)]);
}

#[test]
fn a_word_moved_past_its_end_keeps_its_duration() {
    let mut words = vec![word(20, 30)];
    snap(&mut words, &[40]);
    assert_eq!(spans(&words), vec![(40, 50)]);
}

#[test]
fn an_attack_too_far_from_any_word_moves_nothing() {
    let mut words = vec![word(0, 40), word(40, 80)];
    snap(&mut words, &[0, 200]);
    assert_eq!(spans(&words), vec![(0, 40), (40, 80)]);
}

#[test]
fn words_and_attacks_pair_in_order_without_crossing() {
    // Deux mots estimés trop tôt : chacun prend l'attaque qui le suit,
    // pas le premier les deux, même si la seconde est plus près de lui.
    assert_eq!(pair(&[0, 30], &[20, 45]), vec![Some(20), Some(45)]);
}
