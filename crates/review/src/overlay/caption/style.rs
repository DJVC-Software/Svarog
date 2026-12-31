//! Le style de sous-titres que la fenêtre lit (`subtitles_get`), dans les
//! mots du rendu (SV-479) : ce que le plan reçoit, comme le serveur le
//! donne à son rendu (`mcp/…/render/subtitles.rs`).
//!
//! Un style qui ne se lit pas — un modèle, une couleur, une borne d'un
//! serveur plus récent — ne se dessine pas : la fenêtre ne devine pas.

use std::num::NonZeroU32;

use svarog_render::AssStyle;
use svarog_timeline::{CaptionHeight, Entrance, Karaoke, Level, TextPreset, Timecode};

use crate::domain::{Height, Highlight, SubtitleStyle, preset_name};

/// `style` dans les mots du rendu ; `None` s'il ne s'y lit pas.
pub fn ass_style(style: &SubtitleStyle) -> Option<AssStyle> {
    let preset = match style.preset.as_deref() {
        Some(name) => Some(preset(name)?),
        None => None,
    };
    let karaoke = match &style.karaoke {
        Some(highlight) => Some(karaoke(highlight)?),
        None => None,
    };
    let positions = style.positions.iter().map(height).collect::<Option<_>>()?;
    Some(AssStyle {
        font: style.font.clone(),
        size: NonZeroU32::new(style.size)?,
        margin: style.margin,
        preset,
        karaoke,
        positions,
    })
}

/// La hauteur que `written` décrit (SV-486), ses bornes dans l'écriture
/// du serveur : des secondes décimales, ou `num/den`.
fn height(written: &Height) -> Option<CaptionHeight> {
    Some(CaptionHeight {
        from: instant(&written.from)?,
        to: instant(&written.to)?,
        y: Level::new(written.y).ok()?,
    })
}

/// Un instant écrit par le serveur.
fn instant(text: &str) -> Option<Timecode> {
    if text.contains('/') {
        return serde_json::from_value(serde_json::Value::String(text.to_owned())).ok();
    }
    Timecode::from_decimal(text).ok()
}

/// Le modèle nommé `name`.
fn preset(name: &str) -> Option<TextPreset> {
    TextPreset::ALL
        .into_iter()
        .find(|preset| preset_name(*preset) == name)
}

/// Le surlignage que `highlight` décrit.
fn karaoke(highlight: &Highlight) -> Option<Karaoke> {
    let entrance = match highlight.entrance.as_str() {
        "none" => Entrance::Cut,
        "fade" => Entrance::Fade,
        "pop" => Entrance::Pop,
        _ => return None,
    };
    Some(Karaoke {
        words_per_group: Level::new(highlight.words_per_group).ok()?,
        accent: highlight.accent.parse().ok()?,
        scale_percent: Level::new(highlight.scale_percent).ok()?,
        entrance,
        uppercase: highlight.uppercase,
        word_pop: highlight.word_pop,
        max_width_percent: highlight
            .max_width_percent
            .map(Level::new)
            .transpose()
            .ok()?,
    })
}
