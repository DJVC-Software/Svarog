//! Le critère de SV-423 sur un vrai ffmpeg : l'ombre, la marge du fond et
//! le gras d'un calque, et le modèle d'un sous-titre incrusté, se
//! mesurent aux pixels.
//!
//! La toile est noire (`common/canvas.rs`) : tout pixel coloré vient du
//! titre. Chaque mesure compare deux rendus du même texte, l'un habillé et
//! l'autre non, pour qu'aucun seuil ne se lise seul : l'ombre rouge allume
//! du rouge que le texte nu n'allume pas, décalé du blanc d'autant que
//! l'ombre le dit ; la marge élargit la bande bleue du fond ; le gras
//! allume plus de blanc que le maigre ; le modèle « Titre `YouTube` » allume
//! du jaune que le sous-titre d'avant n'allume pas.
//!
//! La police est `Liberation Sans`, qui a un fichier gras. Le gras simulé
//! se mesure sur une famille dont le gras est le fichier de la graisse
//! normale, ce que fontconfig déclare d'une police variable : l'index de
//! l'épreuve la pose ainsi sur le fichier maigre de `Liberation Sans`,
//! plutôt que d'exiger une police variable du poste — `Noto Sans` n'est pas
//! sur le runner Ubuntu, et y serait en fichiers statiques (SV-509). Sans
//! `Liberation Sans`, ou sans ffmpeg, le test le dit sur stderr et rend
//! `Ok(())` — une erreur sous `SVAROG_REQUIRE_FFMPEG`.

#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU32;

use svarog_media::FfmpegBinaries;
use svarog_render::{AssStyle, FontIndex, srt_to_ass};
use svarog_timeline::{Align, Finish, Rgba, Shadow, TextPreset, TextStyle};

mod common;

use common::canvas::{Frame, Over, RESOLUTION, drawn};

type TestResult = Result<(), Box<dyn StdError>>;

const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

fn white(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|&channel| channel > 200)
}

fn red(rgb: [u8; 3]) -> bool {
    rgb[0] > 120 && rgb[1] < 70 && rgb[2] < 70
}

fn blue(rgb: [u8; 3]) -> bool {
    rgb[2] > 120 && rgb[0] < 70 && rgb[1] < 70
}

fn yellow(rgb: [u8; 3]) -> bool {
    rgb[0] > 180 && rgb[1] > 150 && rgb[2] < 120
}

/// La moyenne des points sur un axe, en pixels.
fn mean(points: &[(usize, usize)], axis: fn(&(usize, usize)) -> usize) -> i64 {
    let sum: usize = points.iter().map(axis).sum();
    i64::try_from(sum / points.len().max(1)).unwrap_or(i64::MAX)
}

/// L'étendue des points sur un axe, en pixels.
fn span(points: &[(usize, usize)], axis: fn(&(usize, usize)) -> usize) -> i64 {
    let min = points.iter().map(axis).min().unwrap_or(0);
    let max = points.iter().map(axis).max().unwrap_or(0);
    i64::try_from(max - min).unwrap_or(i64::MAX)
}

/// Ce qu'il faut au poste : ffmpeg, et la famille `family`.
fn machine(
    test: &str,
    family: &str,
) -> Result<Option<(FfmpegBinaries, FontIndex)>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let fonts = FontIndex::detect();
    if fonts.resolve(family).is_none() {
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err(format!("{test} : police {family} absente").into());
        }
        eprintln!("{test} : police {family} absente, non joué");
        return Ok(None);
    }
    Ok(Some((binaries, fonts)))
}

/// Le style de base : blanc, 40 pixels, centré, dans `family`.
fn style(family: &str) -> TextStyle {
    TextStyle {
        font_family: family.to_owned(),
        size_px: 40,
        color: WHITE,
        outline: None,
        background: None,
        align: Align::Center,
        finish: Finish::default(),
    }
}

/// La trame de la demi-seconde d'un titre `TITRE` dans `style`.
fn titled(
    (binaries, fonts): &(FfmpegBinaries, FontIndex),
    style: TextStyle,
    name: &str,
) -> Result<Frame, Box<dyn StdError>> {
    let mut frames = drawn(
        binaries,
        fonts,
        Over::Layer("TITRE", style),
        (name, &["0.5"]),
    )?;
    frames.pop().ok_or_else(|| "aucune trame".into())
}

#[test]
fn a_shadow_lights_its_colour_down_right_of_the_text_and_only_with_a_shadow() -> TestResult {
    let family = "Liberation Sans";
    let Some(machine) = machine("text-finish-shadow", family)? else {
        return Ok(());
    };
    let bare = titled(&machine, style(family), "nu")?;
    assert!(bare.points(red).is_empty(), "sans ombre, aucun rouge");
    let mut shadowed = style(family);
    let crimson = Rgba {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };
    shadowed.finish.shadow = Some(Shadow {
        color: crimson,
        offset_x_px: 6,
        offset_y_px: 6,
        blur_px: 0,
    });
    let frame = titled(&machine, shadowed, "ombre")?;
    let (shade, text) = (frame.points(red), frame.points(white));
    assert!(
        shade.len() > 100,
        "l'ombre allume du rouge : {}",
        shade.len()
    );
    let dx = mean(&shade, |p| p.0) - mean(&text, |p| p.0);
    let dy = mean(&shade, |p| p.1) - mean(&text, |p| p.1);
    assert!(
        (dx - 6).abs() <= 2 && (dy - 6).abs() <= 2,
        "décalage ({dx}, {dy})"
    );
    Ok(())
}

#[test]
fn a_box_padding_widens_the_background_on_every_side() -> TestResult {
    let family = "Liberation Sans";
    let Some(machine) = machine("text-finish-box", family)? else {
        return Ok(());
    };
    let mut boxed = style(family);
    boxed.background = Some(Rgba {
        r: 0,
        g: 0,
        b: 255,
        a: 255,
    });
    let tight = titled(&machine, boxed.clone(), "fond")?.points(blue);
    boxed.finish.box_padding_px = 12;
    let padded = titled(&machine, boxed, "marge")?.points(blue);
    let wider = span(&padded, |p| p.0) - span(&tight, |p| p.0);
    let taller = span(&padded, |p| p.1) - span(&tight, |p| p.1);
    assert!(
        (wider - 24).abs() <= 3 && (taller - 24).abs() <= 3,
        "{wider} × {taller}"
    );
    Ok(())
}

/// Combien de blanc le même texte allume, maigre puis gras.
fn weights(family: &str, test: &str) -> Result<Option<(usize, usize)>, Box<dyn StdError>> {
    let Some(machine) = machine(test, family)? else {
        return Ok(None);
    };
    Ok(Some(measured(&machine, family, test)?))
}

/// Combien de blanc le même texte allume dans `family`, maigre puis gras.
fn measured(
    machine: &(FfmpegBinaries, FontIndex),
    family: &str,
    test: &str,
) -> Result<(usize, usize), Box<dyn StdError>> {
    let thin = titled(machine, style(family), &format!("{test}-maigre"))?;
    let mut bold = style(family);
    bold.finish.bold = true;
    let thick = titled(machine, bold, &format!("{test}-gras"))?;
    Ok((thin.points(white).len(), thick.points(white).len()))
}

#[test]
fn a_bold_face_lights_more_of_the_text_than_the_regular_one() -> TestResult {
    if let Some((thin, thick)) = weights("Liberation Sans", "gras")? {
        assert!(thick * 100 > thin * 115, "maigre {thin}, gras {thick}");
    }
    Ok(())
}

/// La mutation qu'elle tue, dans `compile/text/plan.rs` : le gras demandé
/// perdu quand la famille n'a pas de fichier gras à elle.
#[test]
fn a_faux_bold_on_a_variable_font_lights_more_of_the_text_too() -> TestResult {
    let Some((binaries, fonts)) = machine("gras-simule", "Liberation Sans")? else {
        return Ok(());
    };
    let regular = fonts.resolve("Liberation Sans").ok_or("police maigre")?;
    let family = "Variable";
    let variable: FontIndex = [(family, regular), ("Variable Bold", regular)]
        .into_iter()
        .collect();
    assert_eq!(variable.resolve_bold(family), None, "un gras à part");
    let (thin, thick) = measured(&(binaries, variable), family, "gras-simule")?;
    assert!(thick * 100 > thin * 115, "maigre {thin}, gras {thick}");
    Ok(())
}

/// La trame de la demi-seconde d'un sous-titre incrusté sous `preset`.
fn subtitled(
    (binaries, fonts): &(FfmpegBinaries, FontIndex),
    preset: Option<TextPreset>,
    name: &str,
) -> Result<Frame, Box<dyn StdError>> {
    let style = AssStyle {
        positions: Vec::new(),
        font: "Liberation Sans".to_owned(),
        size: NonZeroU32::new(40).ok_or("taille nulle")?,
        margin: 20,
        preset,
        karaoke: None,
    };
    let srt = "1\n00:00:00,000 --> 00:00:01,000\nSOUS-TITRE\n";
    let dir = common::temp_dir(&format!("script-{name}"))?;
    let script = dir.join("sous-titres.ass");
    fs::write(&script, srt_to_ass(srt, &style, RESOLUTION)?)?;
    let mut frames = drawn(binaries, fonts, Over::Script(&script), (name, &["0.5"]))?;
    let _ = fs::remove_dir_all(&dir);
    frames.pop().ok_or_else(|| "aucune trame".into())
}

#[test]
fn a_subtitle_preset_draws_in_its_colours_where_the_plain_style_does_not() -> TestResult {
    let Some(machine) = machine("subtitle-preset", "Liberation Sans")? else {
        return Ok(());
    };
    let plain = subtitled(&machine, None, "sans-modele")?;
    assert!(
        plain.points(yellow).is_empty(),
        "le style d'avant est blanc"
    );
    assert!(plain.points(white).len() > 100, "le sous-titre se voit");
    let youtube = subtitled(&machine, Some(TextPreset::YoutubeTitle), "youtube")?;
    assert!(
        youtube.points(yellow).len() > 100,
        "le modèle écrit en jaune"
    );
    Ok(())
}
