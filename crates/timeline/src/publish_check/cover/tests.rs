//! Le titre de la couverture, sur une image verticale 1080 × 1920 : la
//! zone sûre de `TikTok` va de x 0 à 85 %, y 10 à 80 % ; son bord retiré,
//! x 54 à 864 px, y 240 à 1488 px.

use super::*;
use crate::ids::IdGen;
use crate::timecode::Timecode;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Le calque du titre `title` sous `preset`, pour `network`, en vertical.
fn titled(title: &str, preset: TextPreset, network: Option<Network>) -> Result<TextLayer, Error> {
    let cover = Cover {
        title,
        preset,
        font: "DejaVu Sans",
        glyphs: None,
        network,
        frame: (1_080, 1_920),
    };
    let range = TimeRange::new(Timecode::ZERO, Timecode::new(1, 25)?)?;
    cover_title(&cover, IdGen::new().fresh()?, range)
}

/// Le bloc estimé de `layer`, en pixels : gauche, haut, droite, bas.
fn block(layer: &TextLayer) -> (i64, i64, i64, i64) {
    let lines: Vec<String> = layer.content().lines().map(str::to_owned).collect();
    let (width, height) = extent(&lines, &layer.style, None);
    let (x, y) = layer.position();
    let x = x.num() * 1_080 / i64::from(x.den().get());
    let y = y.num() * 1_920 / i64::from(y.den().get());
    (x - width / 2, y - height / 2, x + width / 2, y + height / 2)
}

#[test]
fn a_title_stays_inside_the_tiktok_safe_area() -> TestResult {
    let layer = titled(
        "Trois astuces pour un montage",
        TextPreset::Badge,
        Some(Network::TikTok),
    )?;
    let (left, top, right, bottom) = block(&layer);
    assert!(left >= 54 && right <= 864, "{left}..{right}");
    assert!(top >= 240 && bottom <= 1_488, "{top}..{bottom}");
    assert_eq!(layer.anchor, Anchor::Center);
    Ok(())
}

#[test]
fn a_long_title_is_wrapped_into_lines_that_fit() -> TestResult {
    let long = "Le meilleur montage vertical de toute cette semaine enfin";
    let layer = titled(long, TextPreset::Tiktok, Some(Network::Shorts))?;
    assert!(layer.content().lines().count() > 1, "{}", layer.content());
    let (left, _, right, _) = block(&layer);
    assert!(left >= 54 && right <= 864, "{left}..{right}");
    Ok(())
}

#[test]
fn a_word_too_wide_shrinks_the_body_until_it_fits() -> TestResult {
    let layer = titled("ANTICONSTITUTIONNELLEMENT", TextPreset::YoutubeTitle, None)?;
    assert!(layer.style.size_px < 129, "{}", layer.style.size_px);
    let (left, _, right, _) = block(&layer);
    assert!(left >= 54 && right <= 1_026, "{left}..{right}");
    Ok(())
}

#[test]
fn without_a_network_the_title_is_centred_in_the_whole_frame() -> TestResult {
    let layer = titled("Titre", TextPreset::Minimal, None)?;
    assert_eq!(layer.position().0, Ratio::HALF);
    let tiktok = titled("Titre", TextPreset::Minimal, Some(Network::TikTok))?;
    let (x, _) = tiktok.position();
    assert!(x.num() * 2 < i64::from(x.den().get()), "{x:?}");
    Ok(())
}

#[test]
fn the_preset_dresses_the_title() -> TestResult {
    let layer = titled("Étape 1", TextPreset::Badge, Some(Network::Reels))?;
    assert_eq!(
        layer.style,
        TextPreset::Badge.apply(&plain("DejaVu Sans", layer.style.size_px))
    );
    Ok(())
}

#[test]
fn measured_advances_allow_a_larger_body_than_the_estimate() -> TestResult {
    let title = "Trois astuces de montage";
    let advances: BTreeMap<char, u16> = title.chars().map(|glyph| (glyph, 550)).collect();
    let cover = Cover {
        title,
        preset: TextPreset::Badge,
        font: "DejaVu Sans",
        glyphs: Some(Glyphs {
            units_per_em: 1_000,
            advances: &advances,
        }),
        network: Some(Network::TikTok),
        frame: (1_080, 1_920),
    };
    let range = TimeRange::new(Timecode::ZERO, Timecode::new(1, 25)?)?;
    let measured = cover_title(&cover, IdGen::new().fresh()?, range)?;
    let estimated = titled(title, TextPreset::Badge, Some(Network::TikTok))?;
    assert!(
        measured.style.size_px > estimated.style.size_px,
        "{} contre {}",
        measured.style.size_px,
        estimated.style.size_px
    );
    assert!(measured.content().lines().count() <= 3);
    Ok(())
}
