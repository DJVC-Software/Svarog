//! L'écart entre le titre que la fenêtre dessine et celui que ffmpeg rend
//! (SV-470), mesuré sur une toile noire de 1920 × 1080 : le rectangle de
//! chaque encre à 2 pixels près, les mêmes lignes, la même hauteur de
//! capitale à 3 % près.

use svarog_timeline::{
    Anchor, Finish, IdGen, Outline, Ratio, Rgba, Shadow, TextLayer, TimeRange, Timecode,
};

use super::canvas::{Bounds, Built, Picture, drawn, dump, fonts, montage, rendered, style};

type TestResult = Built<()>;

/// L'écart le plus grand entre deux rectangles, bord par bord.
fn gap(ours: Bounds, theirs: Bounds) -> usize {
    [
        ours.0.abs_diff(theirs.0),
        ours.1.abs_diff(theirs.1),
        ours.2.abs_diff(theirs.2),
        ours.3.abs_diff(theirs.3),
    ]
    .into_iter()
    .max()
    .unwrap_or(0)
}

/// Les deux images de `layer` : la fenêtre, puis ffmpeg ; `None` sans
/// ffmpeg ou sans la police.
fn both(layer: TextLayer, name: &str) -> Built<Option<(Picture, Picture)>> {
    let Some(fonts) = fonts()? else {
        return Ok(None);
    };
    let timeline = montage(layer)?;
    let Some(theirs) = rendered(&timeline, &fonts, name)? else {
        return Ok(None);
    };
    let ours = drawn(&timeline, fonts)?;
    dump(&ours, &format!("{name}-fenetre"))?;
    dump(&theirs, &format!("{name}-ffmpeg"))?;
    Ok(Some((ours, theirs)))
}

/// Compare l'encre que `keep` retient dans les deux images : rectangle à
/// 2 pixels, mêmes bandes de lignes, hauteur de la première bande à 3 %.
fn same(
    (ours, theirs): (&Picture, &Picture),
    keep: impl Fn([u8; 3]) -> bool + Copy,
    what: &str,
) -> TestResult {
    let (mine, them) = (ours.bounds(keep), theirs.bounds(keep));
    let (Some(mine), Some(them)) = (mine, them) else {
        return Err(format!("{what} : fenêtre {mine:?}, ffmpeg {them:?}").into());
    };
    let off = gap(mine, them);
    assert!(
        off <= 2,
        "{what} : fenêtre {mine:?}, ffmpeg {them:?}, écart {off}"
    );
    let (lines, theirs_lines) = (ours.bands(keep), theirs.bands(keep));
    assert_eq!(
        lines.len(),
        theirs_lines.len(),
        "{what} : lignes {lines:?} / {theirs_lines:?}"
    );
    #[expect(clippy::cast_precision_loss, reason = "une hauteur de quelques pixels")]
    let height = |band: (usize, usize)| (band.1 - band.0 + 1) as f64;
    let (a, b) = (height(lines[0]), height(theirs_lines[0]));
    assert!((a - b).abs() <= b * 0.03, "{what} : capitales {a} / {b}");
    Ok(())
}

fn white(rgb: [u8; 3]) -> bool {
    rgb.iter().all(|channel| *channel > 200)
}

/// Un calque de `content` dans `style`, posé à `(x, y)` par `anchor`.
fn layer(
    content: &str,
    style: svarog_timeline::TextStyle,
    anchor: Anchor,
    at: (Ratio, Ratio),
) -> Built<TextLayer> {
    let range = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    let mut layer = TextLayer::new(IdGen::new().fresh()?, range, content, style)?;
    layer.anchor = anchor;
    layer.set_position(at.0, at.1)?;
    Ok(layer)
}

#[test]
fn a_plain_title_on_two_lines_lands_where_ffmpeg_draws_it() -> TestResult {
    let title = layer(
        "HEH Ay\nAVA géant",
        style(96),
        Anchor::Center,
        (Ratio::HALF, Ratio::HALF),
    )?;
    let Some((ours, theirs)) = both(title, "nu")? else {
        return Ok(());
    };
    same((&ours, &theirs), white, "texte")
}

#[test]
fn a_badge_keeps_its_box_and_its_text_where_ffmpeg_draws_them() -> TestResult {
    let mut badge = style(80);
    badge.color = Rgba {
        r: 255,
        g: 0,
        b: 0,
        a: 255,
    };
    badge.background = Some(Rgba {
        r: 255,
        g: 212,
        b: 0,
        a: 255,
    });
    badge.finish = Finish {
        box_padding_px: 30,
        box_radius_px: 24,
        ..Finish::default()
    };
    let title = layer(
        "LAVA HATES",
        badge,
        Anchor::BottomCenter,
        (Ratio::HALF, Ratio::new(9, 10)?),
    )?;
    let Some((ours, theirs)) = both(title, "badge")? else {
        return Ok(());
    };
    let yellow = |rgb: [u8; 3]| rgb[0] > 200 && rgb[1] > 160 && rgb[2] < 80;
    let red = |rgb: [u8; 3]| rgb[0] > 180 && rgb[1] < 80 && rgb[2] < 80;
    same((&ours, &theirs), yellow, "fond")?;
    same((&ours, &theirs), red, "texte")
}

#[test]
fn an_outlined_title_with_a_soft_shadow_matches_ffmpeg() -> TestResult {
    let mut dressed = style(96);
    dressed.outline = Some(Outline {
        color: "#0000ffff".parse::<Rgba>()?,
        width_px: 6,
    });
    dressed.finish.shadow = Some(Shadow {
        color: "#ff0000ff".parse::<Rgba>()?,
        offset_x_px: 8,
        offset_y_px: 8,
        blur_px: 6,
    });
    let title = layer(
        "Titre de l'épisode",
        dressed,
        Anchor::TopLeft,
        (Ratio::new(1, 10)?, Ratio::new(1, 10)?),
    )?;
    let Some((ours, theirs)) = both(title, "contour")? else {
        return Ok(());
    };
    let blue = |rgb: [u8; 3]| rgb[2] > 150 && rgb[0] < 100 && rgb[1] < 100;
    let red = |rgb: [u8; 3]| rgb[0] > 120 && rgb[1] < 60 && rgb[2] < 60;
    same((&ours, &theirs), white, "texte")?;
    same((&ours, &theirs), blue, "contour")?;
    let (mine, them) = (ours.bounds(red), theirs.bounds(red));
    let (Some(mine), Some(them)) = (mine, them) else {
        return Err("ombre absente".into());
    };
    assert!(
        gap(mine, them) <= 4,
        "ombre : fenêtre {mine:?}, ffmpeg {them:?}"
    );
    Ok(())
}
