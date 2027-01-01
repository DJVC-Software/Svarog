//! Les critères de SV-478 sur un vrai ffmpeg, mesurés aux pixels : un
//! corps donne la même hauteur de capitale en calque (`drawtext`) et en
//! sous-titre (libass) ; une ombre douce s'étale sous les glyphes ; un fond
//! ne porte pas d'ombre ; le contour d'une police Black laisse ouverts les
//! creux de « 8 ».
//!
//! La toile est noire (`common/canvas.rs`) : tout pixel coloré vient du
//! texte. Les mesures se font sur `Liberation Sans`, que la CI installe ;
//! celle des creux sur `Montserrat Black`, la police des épisodes, qui
//! peut manquer au poste : le test le dit alors sur stderr et rend
//! `Ok(())`, même sous `SVAROG_REQUIRE_FFMPEG`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;

use svarog_media::FfmpegBinaries;
use svarog_render::{AssStyle, FontIndex, srt_to_ass_measured};
use svarog_timeline::{Align, Finish, Outline, Rgba, Shadow, TextPreset, TextStyle};

mod common;

use common::canvas::{Frame, Over, RESOLUTION, drawn};

type TestResult = Result<(), Box<dyn StdError>>;
type Machine = (FfmpegBinaries, FontIndex);

const FAMILY: &str = "Liberation Sans";
const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};
const RED: Rgba = Rgba {
    r: 255,
    g: 0,
    b: 0,
    a: 255,
};

fn white(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|&channel| channel > 200)
}

fn reddish(rgb: [u8; 3]) -> bool {
    rgb[0] > 20 && rgb[1] < 20 && rgb[2] < 20
}

fn blue(rgb: [u8; 3]) -> bool {
    rgb[2] > 120 && rgb[0] < 70 && rgb[1] < 70
}

fn dark(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|&channel| channel < 40)
}

/// La hauteur couverte par `points`, en pixels.
fn height(points: &[(usize, usize)]) -> usize {
    let top = points.iter().map(|p| p.1).min().unwrap_or(0);
    let bottom = points.iter().map(|p| p.1).max().unwrap_or(0);
    bottom - top + 1
}

/// Ce qu'il faut au poste : ffmpeg, et la famille `family` ; `required`
/// fait d'une police absente une erreur sous `SVAROG_REQUIRE_FFMPEG`.
fn machine(test: &str, family: &str, required: bool) -> Result<Option<Machine>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let fonts = FontIndex::detect();
    if fonts.resolve(family).is_none() {
        if required && std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err(format!("{test} : police {family} absente").into());
        }
        eprintln!("{test} : police {family} absente, non joué");
        return Ok(None);
    }
    Ok(Some((binaries, fonts)))
}

/// Le style de base : blanc, `size` pixels, centré, dans `family`.
fn style(family: &str, size: u16) -> TextStyle {
    TextStyle {
        font_family: family.to_owned(),
        size_px: size,
        color: WHITE,
        outline: None,
        background: None,
        align: Align::Center,
        finish: Finish::default(),
    }
}

/// La trame de la demi-seconde du calque `text` dans `style`.
fn titled(
    machine: &Machine,
    text: &str,
    style: TextStyle,
    name: &str,
) -> Result<Frame, Box<dyn StdError>> {
    let (binaries, fonts) = machine;
    let mut frames = drawn(binaries, fonts, Over::Layer(text, style), (name, &["0.5"]))?;
    frames.pop().ok_or_else(|| "aucune trame".into())
}

/// La trame de la demi-seconde du sous-titre `text`, au corps `size`,
/// la police mesurée comme le rendu la mesure.
fn subtitled(
    machine: &Machine,
    text: &str,
    size: u32,
    name: &str,
) -> Result<Frame, Box<dyn StdError>> {
    let (binaries, fonts) = machine;
    let style = AssStyle {
        positions: Vec::new(),
        font: FAMILY.to_owned(),
        size: NonZeroU32::new(size).ok_or("taille nulle")?,
        margin: 20,
        preset: None,
        karaoke: None,
    };
    let face = fonts.metrics(FAMILY, text).ok_or("police illisible")?;
    let srt = format!("1\n00:00:00,000 --> 00:00:01,000\n{text}\n");
    let dir = common::temp_dir(&format!("beaute-{name}"))?;
    let script = dir.join("sous-titres.ass");
    fs::write(
        &script,
        srt_to_ass_measured(&srt, &style, RESOLUTION, &face)?,
    )?;
    // Comme l'export (`ffmpeg/subtitles.rs`) : sans ce dossier, le libass
    // de Windows ne voyait pas la Liberation Sans de la session et
    // dessinait en Arial, 72 px de capitales pour 68 (SV-520).
    fonts.stage(FAMILY, &script)?;
    let mut frames = drawn(binaries, fonts, Over::Script(&script), (name, &["0.5"]))?;
    let _ = fs::remove_dir_all(&dir);
    frames.pop().ok_or_else(|| "aucune trame".into())
}

#[test]
fn a_size_gives_the_same_capital_height_as_a_layer_and_as_a_subtitle() -> TestResult {
    let Some(machine) = machine("beaute-corps", FAMILY, true)? else {
        return Ok(());
    };
    let layer = height(&titled(&machine, "HEH", style(FAMILY, 100), "corps-calque")?.points(white));
    let subtitle = height(&subtitled(&machine, "HEH", 100, "corps-sous-titre")?.points(white));
    // Liberation Sans : des capitales de 0,69 em, 69 px à 100.
    assert!((60..=78).contains(&layer), "calque : {layer} px");
    let gap = layer.abs_diff(subtitle) * 100;
    assert!(
        gap <= layer * 3,
        "calque {layer} px, sous-titre {subtitle} px"
    );
    Ok(())
}

/// Le titre « TITRE » blanc à 40 px, son ombre rouge décalée de 6 px et
/// floue de `blur` px.
fn shadowed(machine: &Machine, blur: u16, name: &str) -> Result<Frame, Box<dyn StdError>> {
    let mut shadowed = style(FAMILY, 40);
    shadowed.finish.shadow = Some(Shadow {
        color: RED,
        offset_x_px: 6,
        offset_y_px: 6,
        blur_px: blur,
    });
    titled(machine, "TITRE", shadowed, name)
}

#[test]
fn a_soft_shadow_spreads_wider_and_fainter_than_a_hard_one() -> TestResult {
    let Some(machine) = machine("beaute-ombre", FAMILY, true)? else {
        return Ok(());
    };
    let hard = shadowed(&machine, 0, "ombre-franche")?;
    let soft = shadowed(&machine, 8, "ombre-douce")?;
    let faint = |rgb: [u8; 3]| reddish(rgb) && rgb[0] < 160;
    let (hard_faint, soft_faint) = (hard.points(faint).len(), soft.points(faint).len());
    assert!(
        soft_faint > hard_faint * 3 + 100,
        "franche {hard_faint}, douce {soft_faint}"
    );
    assert!(
        height(&soft.points(reddish)) > height(&hard.points(reddish)),
        "le flou déborde"
    );
    assert!(
        soft.points(white).len() > 100,
        "le texte reste net par-dessus"
    );
    Ok(())
}

#[test]
fn a_background_casts_no_shadow_beyond_itself() -> TestResult {
    let Some(machine) = machine("beaute-fond", FAMILY, true)? else {
        return Ok(());
    };
    let mut boxed = style(FAMILY, 40);
    boxed.background = Some(Rgba {
        r: 0,
        g: 0,
        b: 255,
        a: 255,
    });
    boxed.finish.box_padding_px = 10;
    boxed.finish.shadow = Some(Shadow {
        color: RED,
        offset_x_px: 8,
        offset_y_px: 8,
        blur_px: 0,
    });
    let frame = titled(&machine, "TITRE", boxed, "fond-ombre")?;
    let fill = frame.points(blue);
    let right = fill.iter().map(|p| p.0).max().unwrap_or(0);
    let bottom = fill.iter().map(|p| p.1).max().unwrap_or(0);
    let outside: Vec<_> = frame
        .points(reddish)
        .into_iter()
        .filter(|p| p.0 > right + 1 || p.1 > bottom + 1)
        .collect();
    assert!(
        outside.is_empty(),
        "ombre hors du fond : {} points",
        outside.len()
    );
    Ok(())
}

#[test]
fn a_black_font_keeps_the_counters_of_step_8_open_under_the_episode_outline() -> TestResult {
    let family = "Montserrat Black";
    let Some(machine) = machine("beaute-creux", family, false)? else {
        return Ok(());
    };
    // Le modèle des épisodes : gras, contour d'un quinzième du corps — ce
    // qui bouchait le 8 —, ici rouge pour qu'il se distingue de la toile.
    let mut episode = TextPreset::Episode.apply(&style(family, 64));
    episode.outline = episode.outline.map(|outline| Outline {
        color: RED,
        ..outline
    });
    let frame = titled(&machine, "STEP 8", episode, "creux-step-8")?;
    let inked = frame.points(|rgb| !dark(rgb));
    let right = inked.iter().map(|p| p.0).max().unwrap_or(0);
    let top = inked.iter().map(|p| p.1).min().unwrap_or(0);
    let tall = height(&inked);
    // Le 8 est le dernier glyphe : large d'environ les trois cinquièmes
    // du corps, son creux du haut au quart de sa hauteur.
    let middle = right.saturating_sub(64 * 3 / 10);
    let upper = top + tall * 27 / 100;
    let hole = frame
        .points(dark)
        .into_iter()
        .filter(|p| p.0.abs_diff(middle) <= 4 && p.1.abs_diff(upper) <= 4)
        .count();
    assert!(
        hole > 0,
        "le creux du haut du 8 est bouché ({tall} px de haut)"
    );
    Ok(())
}
