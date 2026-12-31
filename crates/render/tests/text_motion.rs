//! Le critère de SV-427 sur un vrai ffmpeg : l'entrée et la sortie
//! animées d'un calque se mesurent aux pixels, à l'entrée, au milieu et à
//! la sortie.
//!
//! La toile est noire et dure une seconde (`common/canvas.rs`), le titre
//! blanc la couvre toute. Chaque mesure compare deux instants du même
//! rendu : le fondu n'allume aucun blanc franc au début ni à la fin, mais
//! en allume au milieu ; le pop est plus large à sa première trame qu'au
//! milieu ; le glissement vers le haut est plus bas au début ; la machine
//! à écrire allume moins de pixels au début qu'au milieu.
//!
//! Sans ffmpeg ou sans `Liberation Sans`, le test le dit sur stderr et
//! rend `Ok(())` — une erreur sous `SVAROG_REQUIRE_FFMPEG`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;

use svarog_media::FfmpegBinaries;
use svarog_render::FontIndex;
use svarog_timeline::{
    Align, Animation, AnimationKind, Finish, Rgba, TextMotion, TextStyle, Timecode,
};

mod common;

use common::canvas::{Frame, Over, drawn};

type TestResult = Result<(), Box<dyn StdError>>;

const FAMILY: &str = "Liberation Sans";

fn white(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|&channel| channel > 200)
}

/// Le texte allumé, même faiblement.
fn lit(rgb: [u8; 3]) -> bool {
    rgb.iter().any(|&channel| channel > 24)
}

/// Ce qu'il faut au poste : ffmpeg, et `Liberation Sans`.
fn machine(test: &str) -> Result<Option<(FfmpegBinaries, FontIndex)>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let fonts = FontIndex::detect();
    if fonts.resolve(FAMILY).is_none() {
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err(format!("{test} : police {FAMILY} absente").into());
        }
        eprintln!("{test} : police {FAMILY} absente, non joué");
        return Ok(None);
    }
    Ok(Some((binaries, fonts)))
}

/// Blanc, 40 pixels, centré.
fn style() -> TextStyle {
    TextStyle {
        font_family: FAMILY.to_owned(),
        size_px: 40,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: Finish::default(),
    }
}

/// `kind` en `num/den` s.
fn animation(kind: AnimationKind, (num, den): (i64, u32)) -> Result<Animation, Box<dyn StdError>> {
    Ok(Animation::new(kind, Timecode::new(num, den)?)?)
}

/// Les trames aux instants `at` du titre `TITRE` animé par `motion`.
fn frames(
    (binaries, fonts): &(FfmpegBinaries, FontIndex),
    motion: TextMotion,
    (name, at): (&str, &[&str]),
) -> Result<Vec<Frame>, Box<dyn StdError>> {
    drawn(
        binaries,
        fonts,
        Over::Moving("TITRE", style(), motion),
        (name, at),
    )
}

/// L'étendue des points sur un axe, en pixels.
fn span(points: &[(usize, usize)], axis: fn(&(usize, usize)) -> usize) -> usize {
    let min = points.iter().map(axis).min().unwrap_or(0);
    let max = points.iter().map(axis).max().unwrap_or(0);
    max - min
}

#[test]
fn a_fade_in_and_out_shows_no_full_white_at_the_ends_but_shows_it_in_the_middle() -> TestResult {
    let Some(machine) = machine("text-motion-fade")? else {
        return Ok(());
    };
    let fade = animation(AnimationKind::Fade, (1, 2))?;
    let motion = TextMotion {
        entrance: Some(fade),
        exit: Some(fade),
    };
    let shot = frames(&machine, motion, ("fondu", &["0.2", "0.5", "0.8"]))?;
    let whites: Vec<usize> = shot.iter().map(|frame| frame.points(white).len()).collect();
    assert_eq!(whites[0], 0, "{whites:?}");
    assert!(whites[1] > 50, "{whites:?}");
    assert_eq!(whites[2], 0, "{whites:?}");
    assert!(
        !shot[0].points(lit).is_empty(),
        "le fondu déjà entamé ne se voit pas"
    );
    Ok(())
}

#[test]
fn a_pop_is_wider_on_its_first_frame_than_once_in_place() -> TestResult {
    let Some(machine) = machine("text-motion-pop")? else {
        return Ok(());
    };
    let motion = TextMotion {
        entrance: Some(animation(AnimationKind::Pop, (3, 25))?),
        exit: None,
    };
    let shot = frames(&machine, motion, ("pop", &["0", "0.5"]))?;
    let first = span(&shot[0].points(white), |point| point.0);
    let settled = span(&shot[1].points(white), |point| point.0);
    assert!(first > settled + settled / 10, "{first} contre {settled}");
    Ok(())
}

#[test]
fn a_slide_up_starts_lower_than_it_settles() -> TestResult {
    let Some(machine) = machine("text-motion-slide")? else {
        return Ok(());
    };
    let motion = TextMotion {
        entrance: Some(animation(AnimationKind::SlideUp, (1, 2))?),
        exit: None,
    };
    let shot = frames(&machine, motion, ("glisse", &["0.12", "0.8"]))?;
    let top = |frame: &Frame| frame.points(lit).iter().map(|point| point.1).min();
    let (early, settled) = (top(&shot[0]).ok_or("rien")?, top(&shot[1]).ok_or("rien")?);
    assert!(early > settled + 5, "{early} contre {settled}");
    Ok(())
}

#[test]
fn a_typewriter_lights_fewer_pixels_at_the_start_than_once_typed() -> TestResult {
    let Some(machine) = machine("text-motion-typewriter")? else {
        return Ok(());
    };
    let motion = TextMotion {
        entrance: Some(animation(AnimationKind::Typewriter, (1, 2))?),
        exit: None,
    };
    let shot = frames(&machine, motion, ("machine", &["0.12", "0.8"]))?;
    let early = span(&shot[0].points(white), |point| point.0);
    let typed = span(&shot[1].points(white), |point| point.0);
    assert!(early * 2 < typed, "{early} contre {typed}");
    Ok(())
}
