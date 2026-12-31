//! Les mesures d'une police lues dans son fichier (SV-478), pour le script
//! ASS : le cadratin, la hauteur que libass donne au corps, la graisse et
//! l'avance des caractères d'un texte.
//!
//! **La hauteur est celle de libass** : `usWinAscent + usWinDescent` de la
//! table `OS/2`, à défaut les hauteurs typographiques, à défaut celles de
//! `hhea` — l'ordre de `set_font_metrics` dans libass (`ass_font.c`).

use std::collections::BTreeMap;
use std::fs;
use std::path::Path;

use skrifa::instance::{LocationRef, Size};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, MetadataProvider};

use crate::domain::FaceMetrics;

/// Les mesures du fichier `path`, l'avance de chaque caractère de `text`
/// comprise ; `None` si le fichier ne se lit pas ou n'est pas une police.
pub(super) fn read(path: &Path, text: &str) -> Option<FaceMetrics> {
    let bytes = fs::read(path).ok()?;
    let font = FontRef::from_index(&bytes, 0).ok()?;
    let units_per_em = font.head().ok()?.units_per_em();
    let (line_units, weight) = line_and_weight(&font);
    let charmap = font.charmap();
    let glyphs = font.glyph_metrics(Size::unscaled(), LocationRef::default());
    let mut advances = BTreeMap::new();
    for glyph in text.chars() {
        let advance = charmap
            .map(glyph)
            .and_then(|id| glyphs.advance_width(id))
            .and_then(num_to_u16);
        if let Some(advance) = advance {
            advances.insert(glyph, advance);
        }
    }
    Some(FaceMetrics {
        units_per_em,
        line_units,
        weight,
        advances,
    })
}

/// La hauteur de libass et la graisse déclarée.
fn line_and_weight(font: &FontRef<'_>) -> (u32, u16) {
    let hhea = font.hhea().ok().map(|hhea| {
        let span = i32::from(hhea.ascender().to_i16()) - i32::from(hhea.descender().to_i16());
        u32::try_from(span).unwrap_or(0)
    });
    let Ok(os2) = font.os2() else {
        return (hhea.unwrap_or(0), 400);
    };
    let win = u32::from(os2.us_win_ascent()) + u32::from(os2.us_win_descent());
    let typo = i32::from(os2.s_typo_ascender()) - i32::from(os2.s_typo_descender());
    let line = [Some(win), u32::try_from(typo).ok(), hhea]
        .into_iter()
        .flatten()
        .find(|line| *line > 0)
        .unwrap_or(0);
    (line, os2.us_weight_class())
}

/// Une avance de glyphe, en unités entières.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "arrondie et bornée à l'étendue de u16 juste avant"
)]
fn num_to_u16(width: f32) -> Option<u16> {
    let rounded = width.round();
    (0.0..=f32::from(u16::MAX))
        .contains(&rounded)
        .then_some(rounded as u16)
}
