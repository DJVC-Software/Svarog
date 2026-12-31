//! Le titre d'une couverture (SV-488) : un texte habillé par un modèle de
//! titre, coupé en lignes et à un corps qui tiennent dans la zone sûre du
//! réseau, posé au quart haut de cette zone.
//!
//! **La zone est celle du préréglage d'export** ([`Network::safe_area`]) :
//! jamais sous l'interface de `TikTok`, Reels ou Shorts. Un préréglage
//! sans réseau garde l'image entière. Un bord de [`INSET`] % de la largeur
//! et de [`INSET`] / 2 % de la hauteur reste libre dedans : un titre collé
//! au bord de la zone se lit mal.
//!
//! **La place se mesure aux avances de la police** quand l'appelant les a
//! lues de son fichier ([`Glyphs`]), d'un vingtième de plus, d'un dixième
//! encore en gras. Sans elles, elle s'estime par excès (`zone.rs` estime
//! au plus juste pour dire ce qu'un titre couvre ; ici il faut qu'il n'en
//! déborde jamais) : neuf dixièmes du corps par capitale, chiffre ou
//! signe, sept dixièmes par minuscule, sept vingtièmes par espace. Une
//! ligne fait 1,2 corps ; le contour, l'ombre et le fond s'ajoutent
//! autour. Le corps part de 12 % du petit côté de l'image et
//! descend d'un dixième à la fois tant que le bloc ne tient pas, ou qu'il
//! prend plus de trois lignes.

use std::collections::BTreeMap;

use crate::anchor::Anchor;
use crate::color::Rgba;
use crate::error::Error;
use crate::ids::LayerId;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::text_style::{Align, Finish, TextPreset, TextStyle};

use super::network::Network;
use super::zone::Area;

/// Les familles essayées pour un titre de couverture, dans cet ordre : les
/// deux que les distributions installent presque toujours, celles de
/// GNOME, de Windows et de macOS. Le rendu et la fenêtre prennent la
/// première que le poste porte.
pub const COVER_FONTS: [&str; 6] = [
    "DejaVu Sans",
    "Liberation Sans",
    "Noto Sans",
    "Cantarell",
    "Segoe UI",
    "Helvetica",
];

/// Le bord gardé libre dans la zone sûre, en pour cent de la largeur.
const INSET: i64 = 5;
/// Le plus de lignes d'un titre tant que le corps peut encore baisser :
/// au-delà, un mot par ligne, la couverture ne se lit plus d'un coup
/// d'œil.
const MOST_LINES: usize = 3;
/// Le plus petit corps essayé, en pixels.
const SMALLEST: u16 = 16;

/// Ce qu'une couverture demande de son titre.
#[derive(Debug, Clone, Copy)]
pub struct Cover<'a> {
    /// Le titre ; un saut de ligne y force une ligne.
    pub title: &'a str,
    /// Le modèle qui l'habille.
    pub preset: TextPreset,
    /// La famille de police, telle que le système la nomme.
    pub font: &'a str,
    /// Les avances de ses caractères, lues de son fichier ; `None`, ou un
    /// caractère absent, et la place s'estime par excès.
    pub glyphs: Option<Glyphs<'a>>,
    /// Le réseau du préréglage d'export ; `None` sans réseau.
    pub network: Option<Network>,
    /// Le cadre du projet, en pixels.
    pub frame: (u32, u32),
}

/// Les avances des caractères d'une police, en unités de son cadratin.
#[derive(Debug, Clone, Copy)]
pub struct Glyphs<'a> {
    /// Le cadratin.
    pub units_per_em: u16,
    /// L'avance de chaque caractère mesuré.
    pub advances: &'a BTreeMap<char, u16>,
}

/// La place libre, en pixels de l'image.
#[derive(Debug, Clone, Copy)]
struct Room {
    left: i64,
    top: i64,
    width: i64,
    height: i64,
}

/// Le calque du titre de `cover`, d'identifiant `id`, visible sur
/// `range` : ancré en son centre, au quart haut de la zone sûre.
///
/// # Errors
///
/// Ce que [`TextLayer::new`] refuse du titre : trop long, ou un caractère
/// de commande.
pub fn cover_title(cover: &Cover<'_>, id: LayerId, range: TimeRange) -> Result<TextLayer, Error> {
    let room = room(cover.network, cover.frame);
    let (style, lines, (_, height)) = fitted(cover, room);
    let mut layer = TextLayer::new(id, range, lines.join("\n"), style)?;
    layer.anchor = Anchor::Center;
    let x = room.left + room.width / 2;
    let wanted = room.top + room.height / 4;
    let y = wanted
        .max(room.top + height / 2)
        .min(room.top + room.height - height / 2);
    let (width, tall) = (cover.frame.0.max(1), cover.frame.1.max(1));
    layer.set_position(Ratio::new(x, width)?, Ratio::new(y.max(0), tall)?)?;
    Ok(layer)
}

/// La zone sûre de `network` dans un cadre de `frame` pixels, son bord
/// retiré.
fn room(network: Option<Network>, (width, height): (u32, u32)) -> Room {
    let area = network.map_or(
        Area {
            x: 0,
            y: 0,
            w: 100,
            h: 100,
        },
        Network::safe_area,
    );
    let (width, height) = (i64::from(width), i64::from(height));
    let (inset_x, inset_y) = (width * INSET / 100, height * INSET / 200);
    Room {
        left: area.x * width / 100 + inset_x,
        top: area.y * height / 100 + inset_y,
        width: (area.w * width / 100 - 2 * inset_x).max(1),
        height: (area.h * height / 100 - 2 * inset_y).max(1),
    }
}

/// Le style, les lignes et la place estimée du titre au plus grand corps
/// qui tienne dans `room`, et au plus petit si aucun ne tient.
fn fitted(cover: &Cover<'_>, room: Room) -> (TextStyle, Vec<String>, (i64, i64)) {
    let short = cover.frame.0.min(cover.frame.1);
    let mut size = u16::try_from(short * 12 / 100)
        .unwrap_or(u16::MAX)
        .max(SMALLEST);
    loop {
        let style = cover.preset.apply(&plain(cover.font, size));
        let ruler = Ruler {
            size,
            bold: style.finish.bold,
            glyphs: cover.glyphs,
        };
        let lines = wrapped(cover.title, ruler, room.width - padding(&style).0);
        let extent = extent(&lines, &style, cover.glyphs);
        let fits = extent.0 <= room.width && extent.1 <= room.height && lines.len() <= MOST_LINES;
        if fits || size <= SMALLEST {
            return (style, lines, extent);
        }
        size = size.saturating_sub((size / 10).max(1)).max(SMALLEST);
    }
}

/// Blanc, centré, en `font` au corps `size` : ce que le modèle habille.
fn plain(font: &str, size: u16) -> TextStyle {
    TextStyle {
        font_family: font.to_owned(),
        size_px: size,
        color: Rgba {
            r: 0xff,
            g: 0xff,
            b: 0xff,
            a: 0xff,
        },
        outline: None,
        background: None,
        align: Align::Center,
        finish: Finish::default(),
    }
}

/// Ce qui mesure une ligne : le corps, le gras et les avances connues.
#[derive(Clone, Copy)]
struct Ruler<'a> {
    size: u16,
    bold: bool,
    glyphs: Option<Glyphs<'a>>,
}

impl Ruler<'_> {
    /// L'avance de `glyph`, mesurée si la police la donne — d'un dixième
    /// de plus en gras, d'un vingtième de plus toujours —, sinon estimée
    /// par excès.
    fn advance(self, glyph: char) -> i64 {
        let size = i64::from(self.size);
        let measured = self.glyphs.and_then(|glyphs| {
            let units = i64::from(*glyphs.advances.get(&glyph)?);
            let em = i64::from(glyphs.units_per_em.max(1));
            let bold = if self.bold { 11 } else { 10 };
            Some(units * size * bold * 21 / (em * 200))
        });
        measured.unwrap_or(if glyph.is_whitespace() {
            size * 7 / 20
        } else if glyph.is_lowercase() {
            size * 7 / 10
        } else {
            size * 9 / 10
        })
    }

    /// La largeur de `line`.
    fn measured(self, line: &str) -> i64 {
        line.chars().map(|glyph| self.advance(glyph)).sum()
    }
}

/// `title` coupé en lignes d'au plus `room` pixels sous `ruler`, mot à
/// mot ; un mot plus long qu'une ligne reste seul sur la sienne.
fn wrapped(title: &str, ruler: Ruler<'_>, room: i64) -> Vec<String> {
    let mut lines = Vec::new();
    for forced in title.lines() {
        let mut line = String::new();
        for word in forced.split_whitespace() {
            let longer = if line.is_empty() {
                word.to_owned()
            } else {
                format!("{line} {word}")
            };
            if !line.is_empty() && ruler.measured(&longer) > room {
                lines.push(std::mem::replace(&mut line, word.to_owned()));
            } else {
                line = longer;
            }
        }
        if !line.is_empty() {
            lines.push(line);
        }
    }
    lines
}

/// Ce que le contour, l'ombre et le fond ajoutent autour des glyphes, en
/// largeur puis en hauteur.
fn padding(style: &TextStyle) -> (i64, i64) {
    let finish = &style.finish;
    let outline = style.outline.map_or(0, |outline| outline.width_px);
    let box_outline = finish.box_outline.map_or(0, |outline| outline.width_px);
    let around = 2 * i64::from(outline + box_outline);
    let boxed = if style.background.is_some() {
        2 * i64::from(finish.box_padding_px)
    } else {
        0
    };
    let (shadow_x, shadow_y) = finish.shadow.map_or((0, 0), |shadow| {
        let blur = 2 * i64::from(shadow.blur_px);
        (
            i64::from(shadow.offset_x_px).abs() + blur,
            i64::from(shadow.offset_y_px).abs() + blur,
        )
    });
    (around + boxed + shadow_x, around + boxed + shadow_y)
}

/// La largeur et la hauteur estimées du bloc de `lines` dans `style`.
fn extent(lines: &[String], style: &TextStyle, glyphs: Option<Glyphs<'_>>) -> (i64, i64) {
    let size = style.size_px;
    let ruler = Ruler {
        size,
        bold: style.finish.bold,
        glyphs,
    };
    let widest = lines
        .iter()
        .map(|line| ruler.measured(line))
        .max()
        .unwrap_or(0);
    let count = i64::try_from(lines.len().max(1)).unwrap_or(1);
    let spacing = (count - 1) * i64::from(style.finish.line_spacing_px);
    let (pad_x, pad_y) = padding(style);
    (
        widest + pad_x,
        count * i64::from(size) * 6 / 5 + spacing + pad_y,
    )
}

#[cfg(test)]
mod tests;
