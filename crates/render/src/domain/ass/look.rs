//! L'apparence qu'écrit la ligne `Style:` d'un script ASS : couleurs,
//! gras, contour, ombre et fond, du champ `PrimaryColour` au champ
//! `Alignment`.
//!
//! **Sans modèle, la ligne d'avant**, à l'octet : blanc, contour noir de
//! 2 px, sans ombre, aligné en bas au centre. Un modèle (SV-423) se lit
//! par [`TextPreset::apply`] sur un style du corps du sous-titre, puis se
//! traduit dans les mots de libass :
//!
//! - une couleur s'écrit `&HAABBGGRR`, l'opacité **inversée** (`00`
//!   opaque) ;
//! - un fond passe par `BorderStyle: 3` : libass y dessine une boîte de la
//!   couleur `OutlineColour` autour de chaque ligne, débordant de
//!   `Outline` pixels — la marge du fond ; libass y ombre **la boîte**, et
//!   l'ombre ne portant que sur les glyphes (SV-478), un fond n'a pas
//!   d'ombre ;
//! - une ombre franche n'a qu'une profondeur, vers le bas et la droite
//!   (`Shadow`), dans la couleur `BackColour` : la plus grande des deux du
//!   modèle ;
//! - **une ombre douce est un second style**, `Shade` : `\blur` floute le
//!   contour avec l'ombre (mesuré sur ffmpeg 9 : le contour noir y devient
//!   un halo), si bien que l'ombre floue se dessine à part, sous le texte,
//!   dans sa couleur, contour compris, décalée et floutée ; le texte garde
//!   un contour net (`ass.rs`, `karaoke/line.rs`).
//!
//! **Les règles du rendu des titres valent ici** (SV-478) : le gras est
//! ignoré sur une famille déjà noire, que libass épaissirait par un gras
//! synthétique, et le contour est plafonné pour garder les creux ouverts.

use svarog_timeline::{Align, Finish, Rgba, Shadow, TextPreset, TextStyle};

use super::super::face::{FaceMetrics, heavy, outline_cap};
use super::plan::{CaptionDress, CaptionShade, Edge};

/// Les champs de `PrimaryColour` à `Alignment` d'avant ce ticket.
const PLAIN: &str = "&H00FFFFFF,&H000000FF,&H00000000,&H00000000,\
     0,0,0,0,100,100,0,0,1,2,0,2";

/// L'apparence d'un style : les champs de la ligne `Style:` du texte, et
/// l'ombre douce s'il en a une.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Look {
    pub(super) fields: String,
    pub(super) shade: Option<Shade>,
    /// La même apparence en valeurs, pour le plan (SV-479).
    pub(super) dress: CaptionDress,
    /// L'ombre douce en valeurs.
    pub(super) soft: Option<CaptionShade>,
}

/// L'ombre douce : les champs du style `Shade`, son décalage et son flou,
/// en pixels.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Shade {
    pub(super) fields: String,
    pub(super) offset: (i16, i16),
    pub(super) blur: u16,
}

/// La police d'un sous-titre telle que l'apparence la lit : son nom et
/// ses mesures.
#[derive(Debug, Clone, Copy)]
pub(super) struct Font<'a> {
    pub(super) family: &'a str,
    pub(super) face: &'a FaceMetrics,
}

/// L'apparence du modèle `preset` pour un corps de `size` pixels dans
/// `font` ; celle d'avant sans modèle.
pub(super) fn look(preset: Option<TextPreset>, size: u32, font: Font<'_>) -> Look {
    let Some(preset) = preset else {
        return plain();
    };
    let style = preset.apply(&base(size));
    let weight = (font.face.weight > 0).then_some(font.face.weight);
    let weighty = heavy(font.family, weight);
    let shadow = style.finish.shadow.filter(|_| style.background.is_none());
    let (hard, soft) = match shadow {
        Some(shadow) if shadow.blur_px > 0 => (None, Some(shadow)),
        other => (other, None),
    };
    let depth = hard.map_or(0, |s| s.offset_x_px.max(s.offset_y_px).max(0));
    let cap = u16::try_from(outline_cap(size, weighty)).unwrap_or(u16::MAX);
    let dress = CaptionDress {
        fill: style.color,
        bold: style.finish.bold && !weighty,
        edge: edge(&style, cap),
        shadow: hard
            .filter(|_| depth > 0)
            .map(|s| (u16::try_from(depth).unwrap_or(0), s.color)),
    };
    let width = match dress.edge {
        Edge::Bare => 0,
        Edge::Outline { width, .. } => width,
        Edge::Box { padding, .. } => padding,
    };
    let bold = if dress.bold { -1 } else { 0 };
    Look {
        fields: fields(&dress, hard.map(|s| s.color), depth),
        shade: soft.map(|shadow| shaded(shadow, bold, width)),
        dress,
        soft: soft.map(|shadow| CaptionShade {
            color: shadow.color,
            offset: (shadow.offset_x_px, shadow.offset_y_px),
            blur: shadow.blur_px,
            width,
        }),
    }
}

/// L'apparence d'avant les modèles : blanc, contour noir de 2.
fn plain() -> Look {
    Look {
        fields: PLAIN.to_owned(),
        shade: None,
        dress: CaptionDress {
            fill: WHITE,
            bold: false,
            edge: Edge::Outline {
                width: 2,
                color: BLACK,
            },
            shadow: None,
        },
        soft: None,
    }
}

/// Le bord de `style` : son fond, sinon son contour plafonné à `cap`.
fn edge(style: &TextStyle, cap: u16) -> Edge {
    match (style.background, style.outline) {
        (Some(color), _) => Edge::Box {
            padding: style.finish.box_padding_px,
            color,
        },
        (None, Some(outline)) => Edge::Outline {
            width: outline.width_px.min(cap),
            color: outline.color,
        },
        (None, None) => Edge::Bare,
    }
}

/// Les champs de `PrimaryColour` à `Alignment` de `dress`, l'ombre franche
/// de `back` à `depth` pixels.
fn fields(dress: &CaptionDress, back: Option<Rgba>, depth: i16) -> String {
    let primary = colour(dress.fill);
    let bold = if dress.bold { -1 } else { 0 };
    let back = back.map_or_else(|| colour(TRANSPARENT), colour);
    let (border, edge, width) = match dress.edge {
        Edge::Box { padding, color } => (3, colour(color), padding),
        Edge::Outline { width, color } => (1, colour(color), width),
        Edge::Bare => (1, colour(TRANSPARENT), 0),
    };
    format!(
        "{primary},&H000000FF,{edge},{back},{bold},0,0,0,100,100,0,0,{border},{width},{depth},2"
    )
}

/// L'ombre douce `shadow` : les glyphes et leur contour de `width`
/// pixels, gras si `bold` vaut `-1`, dans sa couleur.
fn shaded(shadow: Shadow, bold: i8, width: u16) -> Shade {
    let ink = colour(shadow.color);
    let back = colour(TRANSPARENT);
    Shade {
        fields: format!("{ink},&H000000FF,{ink},{back},{bold},0,0,0,100,100,0,0,1,{width},0,2"),
        offset: (shadow.offset_x_px, shadow.offset_y_px),
        blur: shadow.blur_px,
    }
}

/// Un style blanc du corps `size`, sur lequel le modèle se pose.
fn base(size: u32) -> TextStyle {
    TextStyle {
        font_family: String::new(),
        size_px: u16::try_from(size).unwrap_or(u16::MAX),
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

const TRANSPARENT: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 0,
};

const WHITE: Rgba = Rgba {
    r: 255,
    g: 255,
    b: 255,
    a: 255,
};

const BLACK: Rgba = Rgba {
    r: 0,
    g: 0,
    b: 0,
    a: 255,
};

/// `color` dans la forme de libass : `&HAABBGGRR`, l'opacité inversée.
fn colour(color: Rgba) -> String {
    format!(
        "&H{:02X}{:02X}{:02X}{:02X}",
        255 - color.a,
        color.b,
        color.g,
        color.r
    )
}

#[cfg(test)]
mod tests;
