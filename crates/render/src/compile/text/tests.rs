use std::error::Error as StdError;
use std::ffi::OsString;
use std::num::NonZeroU32;
use std::path::PathBuf;

use svarog_media::MediaIndex;
use svarog_timeline::{
    Align, Anchor, FrameRate, IdGen, LayerId, Outline, Ratio, Rgba, TextStyle, TimeRange, Timecode,
    TimelineSettings,
};

use crate::Assets;
use crate::fonts::FontIndex;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Blanc à 48 px, sans contour ni fond, lignes centrées.
fn style() -> TextStyle {
    TextStyle {
        font_family: "DejaVu Sans".to_owned(),
        size_px: 48,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: svarog_timeline::Finish::default(),
    }
}

/// Calque `content` visible de 0 à 2 s, centré dans l'image.
fn layer(content: &str) -> Result<TextLayer, Box<dyn StdError>> {
    let id: LayerId = IdGen::new().fresh()?;
    let range = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?;
    Ok(TextLayer::new(id, range, content, style())?)
}

/// Le texte du nœud que `layer` écrit à ses propres instants, ou le
/// message du refus : les deux se lisent dans la même assertion.
fn written(layer: &TextLayer, fonts: &FontIndex) -> Result<String, Box<dyn StdError>> {
    shown_at(layer, layer.range, fonts)
}

/// Le texte du nœud que `layer` écrit quand il se dessine en `visible`.
fn shown_at(
    layer: &TextLayer,
    visible: TimeRange,
    fonts: &FontIndex,
) -> Result<String, Box<dyn StdError>> {
    let settings = TimelineSettings::new(
        NonZeroU32::new(48_000).ok_or("base nulle")?,
        FrameRate::FPS_25,
        (1_920, 1_080),
    )?;
    let media = MediaIndex::default();
    let assets = Assets {
        media: &media,
        fonts,
        effects: crate::EffectBook::none(),
    };
    let mut builder = Builder::new(settings, assets);
    let image = builder.labels.video();
    let out = builder.labels.video();
    let shown = Shown {
        layer,
        visible,
        own: visible,
    };
    Ok(match builder.text_layer(&shown, image, out) {
        Ok(()) => builder.graph.to_string(),
        Err(refusal) => refusal.to_string(),
    })
}

/// L'index qui connaît la police des calques de ces tests.
fn fonts() -> FontIndex {
    [("DejaVu Sans", "/polices/DejaVuSans.ttf")]
        .into_iter()
        .collect()
}

#[test]
fn a_plain_layer_draws_its_text_where_its_anchor_puts_it() -> TestResult {
    assert_eq!(
        written(&layer("Titre")?, &fonts())?,
        concat!(
            "[v2]drawtext=text=Titre:expansion=none:fontfile=/polices/DejaVuSans.ttf",
            ":fontsize=48:fontcolor=0xffffffff:text_align=center",
            r":x=w*1/2-text_w/2:y=h*1/2-text_h/2:enable=gte(t\,0)*lt(t\,2)[v3]"
        )
    );
    Ok(())
}

/// Les `fontsize` des nœuds de `graph`, dans l'ordre où ils se posent.
fn sizes(graph: &str) -> Vec<&str> {
    graph
        .split(":fontsize=")
        .skip(1)
        .filter_map(|rest| rest.split(':').next())
        .collect()
}

/// Un pop de 0,12 s à 25 i/s (SV-516) : ses trois images, à 0, 40 et
/// 80 ms, ont chacune leur nœud, au corps que ffmpeg 9 calculerait à
/// leur instant, et le reste du calque le sien, au corps posé. Aucun
/// corps ne lit `t` : c'est ce qui fait planter le ffmpeg 8.0.1
/// d'Ubuntu 26.04.
#[test]
fn a_pop_writes_one_fixed_size_node_per_frame_of_its_gesture() -> TestResult {
    let mut layer = layer("Titre")?;
    let pop = svarog_timeline::AnimationKind::Pop;
    layer.motion.entrance = Some(svarog_timeline::Animation::new(pop, Timecode::new(3, 25)?)?);
    let graph = written(&layer, &fonts())?;
    let at = |rank: u8| format!(r"48*(5/4-1/4*clip((({rank}*1/25)-0)/(3/25)\,0\,1))");
    assert_eq!(sizes(&graph), [at(0), at(1), at(2), "48".to_owned()]);
    let enables: Vec<&str> = graph
        .split(":enable=")
        .skip(1)
        .filter_map(|rest| rest.split('[').next())
        .collect();
    let shown = r"gte(t\,0)*lt(t\,2)";
    assert_eq!(
        enables,
        [
            format!(r"{shown}*gte(t\,-0.02)*lt(t\,0.02)"),
            format!(r"{shown}*gte(t\,0.02)*lt(t\,0.06)"),
            format!(r"{shown}*gte(t\,0.06)*lt(t\,0.1)"),
            format!(r"{shown}*(lt(t\,-0.02)+gte(t\,0.1))"),
        ]
    );
    Ok(())
}

/// Un calque immobile garde son nœud unique, au corps écrit tel quel.
#[test]
fn a_still_layer_keeps_a_single_node_at_its_own_size() -> TestResult {
    assert_eq!(sizes(&written(&layer("Titre")?, &fonts())?), ["48"]);
    Ok(())
}

#[test]
fn an_outline_and_a_background_are_written_between_the_text_and_its_place() -> TestResult {
    const BLACK: Rgba = Rgba {
        r: 0,
        g: 0,
        b: 0,
        a: 255,
    };

    let mut layer = layer("Titre")?;
    layer.style.outline = Some(Outline {
        color: BLACK,
        width_px: 2,
    });
    layer.style.background = Some(Rgba { a: 0xcc, ..BLACK });
    let text = written(&layer, &fonts())?;
    assert!(
        text.contains(":borderw=2:bordercolor=0x000000ff:box=1:boxcolor=0x000000cc:x="),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_text_with_the_characters_of_both_levels_is_escaped_and_never_expanded() -> TestResult {
    // Le `%` passe tel quel : c'est `expansion=none` qui le protège,
    // pas un troisième niveau d'échappement.
    let text = written(&layer(r"L'été 50%: a\b, [c];d")?, &fonts())?;
    assert!(
        text.starts_with(r"[v2]drawtext=text=L\\\'été 50%\\: a\\\\b\, \[c\]\;d:expansion=none"),
        "{text}"
    );
    Ok(())
}

#[test]
fn a_family_the_index_does_not_know_leaves_the_layer_without_a_font() -> TestResult {
    assert_eq!(
        written(&layer("Titre")?, &FontIndex::default())?,
        "calque LayerId(0) : aucune police de ce nom sur ce poste"
    );
    Ok(())
}

#[test]
fn the_visible_interval_is_half_open() -> TestResult {
    let mut layer = layer("Titre")?;
    layer.range = TimeRange::new(Timecode::new(2, 1)?, Timecode::new(1, 1)?)?;
    let text = written(&layer, &fonts())?;
    assert!(text.ends_with(r":enable=gte(t\,2)*lt(t\,3)[v3]"), "{text}");
    Ok(())
}

#[test]
fn the_drawn_instants_are_those_the_window_gave_the_layer_not_its_own() -> TestResult {
    // Le calque porte [0, 2) ; rendu dans une fenêtre qui commence en
    // 3 s, il se dessine de 0 à 1 s du flux monté (`stack.rs`).
    let layer = layer("Titre")?;
    let visible = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
    let text = shown_at(&layer, visible, &fonts())?;
    assert!(text.ends_with(r":enable=gte(t\,0)*lt(t\,1)[v3]"), "{text}");
    Ok(())
}

#[test]
fn the_alignment_of_the_lines_is_the_one_the_style_carries() -> TestResult {
    let mut layer = layer("deux\nlignes")?;
    for (align, written_as) in [
        (Align::Left, "left"),
        (Align::Center, "center"),
        (Align::Right, "right"),
    ] {
        layer.style.align = align;
        let text = written(&layer, &fonts())?;
        assert!(
            text.contains(&format!(":text_align={written_as}:")),
            "{text}"
        );
    }
    Ok(())
}

#[test]
fn a_font_file_that_does_not_write_in_utf8_leaves_the_layer_without_a_font() -> TestResult {
    let path = not_utf8();
    assert!(path.to_str().is_none(), "{path:?}");
    let fonts: FontIndex = [("DejaVu Sans", path)].into_iter().collect();
    assert_eq!(
        written(&layer("Titre")?, &fonts)?,
        "calque LayerId(0) : aucune police de ce nom sur ce poste"
    );
    Ok(())
}

/// Un chemin que l'UTF-8 n'écrit pas : un demi-substitut isolé sous
/// Windows, un octet hors UTF-8 ailleurs.
#[cfg(windows)]
fn not_utf8() -> PathBuf {
    use std::os::windows::ffi::OsStringExt;

    PathBuf::from(OsString::from_wide(&[0xD800]))
}

#[cfg(not(windows))]
fn not_utf8() -> PathBuf {
    use std::os::unix::ffi::OsStringExt;

    PathBuf::from(OsString::from_vec(vec![0xFF]))
}

#[test]
fn the_anchor_and_the_position_of_the_layer_decide_the_expressions() -> TestResult {
    let mut layer = layer("Titre")?;
    layer.anchor = Anchor::BottomRight;
    layer.set_position(Ratio::new(9, 10)?, Ratio::new(1, 1)?)?;
    let text = written(&layer, &fonts())?;
    assert!(text.contains(":x=w*9/10-text_w:y=h-text_h:"), "{text}");
    Ok(())
}
