//! Le critère de SV-424 sur un vrai ffmpeg : le mot prononcé d'un
//! sous-titre karaoké porte la couleur d'accent à son instant, et pas
//! avant.
//!
//! Deux mots, « AAA » de 0 à 0,5 s puis « BBB » jusqu'à 1 s, dans un
//! même groupe, sur la toile noire d'une seconde (`common/canvas.rs`),
//! l'accent rouge pur. À 0,25 s, le rouge est à gauche du milieu de
//! l'image — le premier mot — et rien n'en est à droite ; à 0,75 s,
//! c'est l'inverse : le second
//! mot n'était pas rouge avant d'être dit.
//!
//! Sans ffmpeg ou sans `Liberation Sans`, le test le dit sur stderr et
//! rend `Ok(())` — une erreur sous `SVAROG_REQUIRE_FFMPEG`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;

use svarog_media::FfmpegBinaries;
use svarog_render::{AssStyle, FaceMetrics, FontIndex, srt_to_ass, srt_to_ass_measured};
use svarog_timeline::{Entrance, GroupSize, Karaoke, Rgba, WordScale};

mod common;

use common::canvas::{Over, RESOLUTION, drawn};

type TestResult = Result<(), Box<dyn StdError>>;

const SRT: &str = "1\n00:00:00,000 --> 00:00:00,500\nAAA\n\n\
                   2\n00:00:00,500 --> 00:00:01,000\nBBB\n";

fn red(rgb: [u8; 3]) -> bool {
    rgb[0] > 150 && rgb[1] < 80 && rgb[2] < 80
}

/// Les points rouges à gauche et à droite du milieu de l'image.
fn halves(points: &[(usize, usize)]) -> (usize, usize) {
    let middle = usize::try_from(RESOLUTION.0 / 2).unwrap_or(usize::MAX);
    let left = points.iter().filter(|(x, _)| *x < middle).count();
    (left, points.len() - left)
}

/// Ffmpeg et la police du test, s'ils sont au poste.
fn machine(test: &str) -> Result<Option<(FfmpegBinaries, FontIndex)>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let fonts = FontIndex::detect();
    if fonts.resolve("Liberation Sans").is_none() {
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err("police Liberation Sans absente".into());
        }
        eprintln!("{test} : police Liberation Sans absente, non joué");
        return Ok(None);
    }
    Ok(Some((binaries, fonts)))
}

/// Deux mots par groupe, l'accent rouge pur, sans grossir ni animer.
fn style() -> Result<AssStyle, Box<dyn StdError>> {
    Ok(AssStyle {
        positions: Vec::new(),
        font: "Liberation Sans".to_owned(),
        size: NonZeroU32::new(48).ok_or("taille nulle")?,
        margin: 20,
        preset: None,
        karaoke: Some(Karaoke {
            words_per_group: GroupSize::new(2)?,
            accent: Rgba {
                r: 255,
                g: 0,
                b: 0,
                a: 255,
            },
            scale_percent: WordScale::new(100)?,
            entrance: Entrance::Cut,
            uppercase: false,
            word_pop: false,
            max_width_percent: None,
        }),
    })
}

#[test]
fn the_spoken_word_takes_the_accent_at_its_instant_and_not_before() -> TestResult {
    let test = "the_spoken_word_takes_the_accent_at_its_instant_and_not_before";
    let Some((binaries, fonts)) = machine(test)? else {
        return Ok(());
    };
    let dir = common::temp_dir("karaoke")?;
    let script = dir.join("sous-titres.ass");
    fs::write(&script, srt_to_ass(SRT, &style()?, RESOLUTION)?)?;
    let over = Over::Script(&script);
    let frames = drawn(&binaries, &fonts, over, ("karaoke", &["0.25", "0.75"]))?;
    let _ = fs::remove_dir_all(&dir);
    let [first, second] = frames.as_slice() else {
        return Err("deux trames attendues".into());
    };
    let (left, right) = halves(&first.points(red));
    assert!(
        left > 50 && right == 0,
        "à 0,25 s : {left} à gauche, {right} à droite"
    );
    let (left, right) = halves(&second.points(red));
    assert!(
        right > 50 && left == 0,
        "à 0,75 s : {left} à gauche, {right} à droite"
    );
    Ok(())
}

/// « STEP », « TWO », « THE », un tiers de seconde chacun.
const STEP_TWO: &str = "1\n00:00:00,000 --> 00:00:00,330\nSTEP\n\n\
                        2\n00:00:00,330 --> 00:00:00,660\nTWO\n\n\
                        3\n00:00:00,660 --> 00:00:01,000\nTHE\n";

/// Les écarts sans encre entre deux colonnes encrées de la ligne, de
/// gauche à droite, en pixels : début et largeur.
fn blanks(frame: &common::canvas::Frame) -> Vec<(usize, usize)> {
    let inked = frame.points(|rgb| rgb.iter().any(|&channel| channel > 60));
    let width = usize::try_from(RESOLUTION.0).unwrap_or(0);
    let mut columns = vec![false; width];
    for (x, _) in &inked {
        columns[*x] = true;
    }
    let first = columns.iter().position(|&ink| ink).unwrap_or(0);
    let last = columns.iter().rposition(|&ink| ink).unwrap_or(0);
    let mut runs = Vec::new();
    let mut start = None;
    for (x, &ink) in columns.iter().enumerate().take(last + 1).skip(first) {
        match (ink, start) {
            (false, None) => start = Some(x),
            (true, Some(from)) => {
                runs.push((from, x - from));
                start = None;
            }
            _ => {}
        }
    }
    runs
}

/// L'écart entre les deux premiers mots : le plus à gauche des deux plus
/// larges vides de la ligne, les vides entre lettres étant plus étroits
/// qu'une espace.
fn first_gap(frame: &common::canvas::Frame) -> Result<usize, Box<dyn StdError>> {
    let mut runs = blanks(frame);
    runs.sort_by_key(|run| std::cmp::Reverse(run.1));
    let mut words = runs
        .get(..2)
        .ok_or("moins de trois mots à l'image")?
        .to_vec();
    words.sort_by_key(|run| run.0);
    Ok(words[0].1)
}

/// L'écart entre les deux premiers mots aux instants `at` du rendu de
/// `srt` sous `style`, la police mesurée par `face`.
fn gaps(
    (binaries, fonts): &(FfmpegBinaries, FontIndex),
    (srt, style, face): (&str, &AssStyle, &FaceMetrics),
    (name, at): (&str, &[&str]),
) -> Result<Vec<usize>, Box<dyn StdError>> {
    let dir = common::temp_dir(name)?;
    let script = dir.join("sous-titres.ass");
    fs::write(&script, srt_to_ass_measured(srt, style, RESOLUTION, face)?)?;
    let frames = drawn(binaries, fonts, Over::Script(&script), (name, at))?;
    let _ = fs::remove_dir_all(&dir);
    frames.iter().map(first_gap).collect()
}

/// Les réglages de l'épisode, trois mots par groupe, 113 % et le saut du
/// mot, à un corps qui tient « STEP TWO THE » sur la toile.
fn sung() -> Result<AssStyle, Box<dyn StdError>> {
    let mut style = style()?;
    style.size = NonZeroU32::new(32).ok_or("taille nulle")?;
    if let Some(karaoke) = style.karaoke.as_mut() {
        karaoke.words_per_group = GroupSize::new(3)?;
        karaoke.scale_percent = WordScale::new(113)?;
        karaoke.word_pop = true;
    }
    Ok(style)
}

#[test]
fn the_gap_before_the_spoken_word_stays_the_gap_of_a_word_not_spoken() -> TestResult {
    let test = "the_gap_before_the_spoken_word_stays_the_gap_of_a_word_not_spoken";
    let Some(machine) = machine(test)? else {
        return Ok(());
    };
    let mut style = sung()?;
    let face = machine
        .1
        .metrics("Liberation Sans", STEP_TWO)
        .ok_or("police illisible")?;
    // TWO dit, son saut retombé ; puis THE dit, TWO ne l'étant plus.
    let sung = gaps(
        &machine,
        (STEP_TWO, &style, &face),
        ("karaoke-ecart", &["0.5", "0.85"]),
    )?;
    let [said, unsaid] = sung.as_slice() else {
        return Err("deux trames attendues".into());
    };
    // L'écart d'une espace ordinaire : la même ligne, sans karaoké.
    style.karaoke = None;
    let line = "1\n00:00:00,000 --> 00:00:01,000\nSTEP TWO THE\n";
    let plain = gaps(
        &machine,
        (line, &style, &face),
        ("karaoke-espace", &["0.5"]),
    )?;
    let space = *plain.first().ok_or("aucune trame")?;
    let near = |gap: usize, of: usize| gap * 100 >= of * 80 && gap * 100 <= of * 120;
    assert!(
        near(*said, *unsaid),
        "STEP-TWO : {said} px TWO dit, {unsaid} px non dit"
    );
    assert!(
        near(*unsaid, space),
        "STEP-TWO : {unsaid} px en karaoké, {space} px sans"
    );
    Ok(())
}
