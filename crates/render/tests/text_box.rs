//! Le fond arrondi et son contour (SV-427) sur un vrai ffmpeg, mesurés
//! aux pixels.
//!
//! La toile est noire (`common/canvas.rs`) ; le fond est jaune, son
//! contour rouge pour se voir sur le noir. Le coin de l'enveloppe du
//! contour reste noir quand le fond est arrondi, et rouge quand il ne
//! l'est pas ; le milieu de son bord haut est rouge dans les deux cas ;
//! le jaune commence en retrait de l'épaisseur du contour.
//!
//! Sans ffmpeg ou sans `Liberation Sans`, le test le dit sur stderr et
//! rend `Ok(())` — une erreur sous `SVAROG_REQUIRE_FFMPEG`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;

use svarog_media::FfmpegBinaries;
use svarog_render::FontIndex;
use svarog_timeline::{Align, Finish, Outline, Rgba, TextStyle};

mod common;

use common::canvas::{Frame, Over, RESOLUTION, drawn};

type TestResult = Result<(), Box<dyn StdError>>;

const FAMILY: &str = "Liberation Sans";

fn red(rgb: [u8; 3]) -> bool {
    rgb[0] > 150 && rgb[1] < 80 && rgb[2] < 80
}

fn yellow(rgb: [u8; 3]) -> bool {
    rgb[0] > 180 && rgb[1] > 150 && rgb[2] < 100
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

/// Noir sur un fond jaune de marge 16, contour rouge de 4, de rayon
/// `radius`.
fn banner(radius: u16) -> TextStyle {
    let rgba = |r, g, b| Rgba { r, g, b, a: 255 };
    TextStyle {
        font_family: FAMILY.to_owned(),
        size_px: 32,
        color: rgba(0, 0, 0),
        outline: None,
        background: Some(rgba(255, 212, 0)),
        align: Align::Center,
        finish: Finish {
            box_padding_px: 16,
            box_radius_px: radius,
            box_outline: Some(Outline {
                color: rgba(255, 0, 0),
                width_px: 4,
            }),
            ..Finish::default()
        },
    }
}

/// La trame de la demi-seconde du bandeau de rayon `radius`.
fn shot(
    machine: &(FfmpegBinaries, FontIndex),
    radius: u16,
    name: &str,
) -> Result<Frame, Box<dyn StdError>> {
    let (binaries, fonts) = machine;
    let mut frames = drawn(
        binaries,
        fonts,
        Over::Layer("BANDEAU", banner(radius)),
        (name, &["0.5"]),
    )?;
    frames.pop().ok_or_else(|| "aucune trame".into())
}

/// L'enveloppe des points : gauche, haut, droite, bas.
fn hull(points: &[(usize, usize)]) -> Result<[usize; 4], Box<dyn StdError>> {
    let xs = points.iter().map(|point| point.0);
    let ys = points.iter().map(|point| point.1);
    Ok([
        xs.clone().min().ok_or("vide")?,
        ys.clone().min().ok_or("vide")?,
        xs.max().ok_or("vide")?,
        ys.max().ok_or("vide")?,
    ])
}

/// Le pixel `(x, y)` de `frame`.
fn at(frame: &Frame, (x, y): (usize, usize)) -> [u8; 3] {
    let offset = (y * RESOLUTION.0 as usize + x) * 3;
    [frame.0[offset], frame.0[offset + 1], frame.0[offset + 2]]
}

#[test]
fn a_rounded_box_leaves_its_corner_black_and_keeps_its_edges() -> TestResult {
    let Some(machine) = machine("text-box-rounded")? else {
        return Ok(());
    };
    let round = shot(&machine, 12, "arrondi")?;
    let square = shot(&machine, 0, "droit")?;
    let [left, top, right, bottom] = hull(&round.points(red))?;
    assert!(
        !red(at(&round, (left + 1, top + 1))),
        "coin arrondi encore rouge"
    );
    assert!(
        red(at(&round, (left.midpoint(right), top + 1))),
        "bord haut absent"
    );
    let [s_left, s_top, ..] = hull(&square.points(red))?;
    assert!(
        red(at(&square, (s_left + 1, s_top + 1))),
        "coin droit sans contour"
    );
    let [y_left, y_top, y_right, y_bottom] = hull(&round.points(yellow))?;
    for (inner, outer) in [
        (y_left, left),
        (y_top, top),
        (right, y_right),
        (bottom, y_bottom),
    ] {
        let inset = inner.abs_diff(outer);
        assert!((3..=6).contains(&inset), "retrait de {inset} pixels");
    }
    Ok(())
}
