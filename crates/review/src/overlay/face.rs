//! Une police ouverte pour les titres de la lecture (SV-470) : ses lignes
//! façonnées comme `drawtext` les façonne, ses glyphes en tracés.
//!
//! **Le façonnage est celui de `HarfBuzz`** (`harfrust`), crénage compris :
//! `drawtext` passe chaque ligne par `HarfBuzz`, et mesuré sur ffmpeg 9 en
//! Liberation Sans à 100 pixels, « AVA » fait 186 pixels de large quand
//! la somme de ses avances en ferait 200.
//!
//! **Le corps est le cadratin en pixels**, comme `FT_Set_Pixel_Sizes` le
//! lit : un `fontsize` de 100 donne un cadratin de 100 pixels.
//!
//! **La hauteur de ligne est celle de `FreeType`** : l'écart de l'ascendante
//! à la descendante, plus l'interligne de la police, mis au corps et
//! arrondi au pixel le plus proche (`ft_recompute_scaled_metrics`).

use std::sync::Arc;

use harfrust::{Feature, ShaperData, Tag, UnicodeBuffer};
use skrifa::instance::{LocationRef, Size};
use skrifa::outline::{DrawSettings, OutlinePen};
use skrifa::raw::TableProvider;
use skrifa::{FontRef, GlyphId, MetadataProvider};
use vello_cpu::kurbo::BezPath;

/// Une police lue, et ce que son façonnage garde d'un appel à l'autre.
pub struct Face {
    bytes: Arc<[u8]>,
    shaper: ShaperData,
}

/// Un glyphe façonné : le glyphe, son avance et son décalage, en pixels.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Shaped {
    pub glyph: u32,
    pub advance: f64,
    pub offset: (f64, f64),
    /// L'octet du texte d'où vient le glyphe.
    pub cluster: u32,
}

impl std::fmt::Debug for Face {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Face")
            .field("bytes", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

impl Face {
    /// La police de `bytes` ; `None` si ce n'en est pas une.
    pub fn new(bytes: Arc<[u8]>) -> Option<Self> {
        let font = FontRef::from_index(&bytes, 0).ok()?;
        let shaper = ShaperData::new(&font);
        Some(Self { bytes, shaper })
    }

    fn font(&self) -> Option<FontRef<'_>> {
        FontRef::from_index(&self.bytes, 0).ok()
    }

    /// Les glyphes de `line` façonnée au corps de `size` pixels.
    pub fn shape(&self, line: &str, size: f64) -> Vec<Shaped> {
        self.shaped(line, size, true)
    }

    /// Les glyphes de `line` façonnée sans crénage (SV-479) : libass ne
    /// crène pas un script qui ne dit pas `Kerning: yes`, et mesuré sur
    /// ffmpeg 9, « LAVA » s'y écrit à l'avance de chaque glyphe.
    pub fn shape_unkerned(&self, line: &str, size: f64) -> Vec<Shaped> {
        self.shaped(line, size, false)
    }

    fn shaped(&self, line: &str, size: f64, kerned: bool) -> Vec<Shaped> {
        let Some(font) = self.font() else {
            return Vec::new();
        };
        let shaper = self.shaper.shaper(&font).build();
        let scale = size / f64::from(shaper.units_per_em().max(1));
        let mut buffer = UnicodeBuffer::new();
        buffer.push_str(line);
        buffer.guess_segment_properties();
        let unkerned = [Feature::new(Tag::new(b"kern"), 0, ..)];
        let features: &[Feature] = if kerned { &[] } else { &unkerned };
        let options = harfrust::ShapeOptions::new().features(features);
        let glyphs = shaper.shape(buffer, options);
        let infos = glyphs.glyph_infos().iter();
        infos
            .zip(glyphs.glyph_positions())
            .map(|(info, at)| Shaped {
                glyph: info.glyph_id,
                advance: f64::from(at.x_advance) * scale,
                offset: (
                    f64::from(at.x_offset) * scale,
                    f64::from(at.y_offset) * scale,
                ),
                cluster: info.cluster,
            })
            .collect()
    }

    /// Le tracé du glyphe `glyph` au corps de `size` pixels, l'origine sur
    /// la ligne de base, les y vers le haut ; vide s'il ne se trace pas.
    pub fn outline(&self, glyph: u32, size: f64) -> BezPath {
        let mut pen = Pen(BezPath::new());
        if let Some(outline) = self
            .font()
            .and_then(|font| font.outline_glyphs().get(GlyphId::new(glyph)))
        {
            #[expect(clippy::cast_possible_truncation, reason = "un corps en pixels")]
            let settings = DrawSettings::unhinted(Size::new(size as f32), LocationRef::default());
            // Un glyphe qui ne se trace pas ne se dessine pas : rien à dire
            // de plus que son absence.
            let _ = outline.draw(settings, &mut pen);
        }
        pen.0
    }

    /// La hauteur de ligne au corps de `size` pixels, comme `FreeType` la
    /// calcule.
    pub fn line_height(&self, size: f64) -> f64 {
        let Some(font) = self.font() else {
            return size;
        };
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let scale = size / f64::from(metrics.units_per_em.max(1));
        let units = f64::from(metrics.ascent) - f64::from(metrics.descent);
        ((units + f64::from(metrics.leading)) * scale).round()
    }

    /// L'ascendante et la descendante que libass donne à une ligne, en
    /// fraction du cadratin (SV-479) : `usWinAscent` et `usWinDescent` de
    /// la table `OS/2`, à défaut celles de `hhea` (`set_font_metrics` de
    /// `ass_font.c`).
    pub fn win(&self) -> (f64, f64) {
        let Some(font) = self.font() else {
            return (0.8, 0.2);
        };
        let metrics = font.metrics(Size::unscaled(), LocationRef::default());
        let em = f64::from(metrics.units_per_em.max(1));
        let os2 = font.os2().ok().map(|os2| {
            (
                f64::from(os2.us_win_ascent()),
                f64::from(os2.us_win_descent()),
            )
        });
        let (ascent, descent) = os2
            .filter(|(a, d)| a + d > 0.0)
            .unwrap_or((f64::from(metrics.ascent), -f64::from(metrics.descent)));
        (ascent / em, descent / em)
    }
}

/// Le crayon qui écrit un tracé de skrifa en tracé de kurbo.
struct Pen(BezPath);

impl OutlinePen for Pen {
    fn move_to(&mut self, x: f32, y: f32) {
        self.0.move_to((f64::from(x), f64::from(y)));
    }

    fn line_to(&mut self, x: f32, y: f32) {
        self.0.line_to((f64::from(x), f64::from(y)));
    }

    fn quad_to(&mut self, cx0: f32, cy0: f32, x: f32, y: f32) {
        self.0.quad_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn curve_to(&mut self, cx0: f32, cy0: f32, cx1: f32, cy1: f32, x: f32, y: f32) {
        self.0.curve_to(
            (f64::from(cx0), f64::from(cy0)),
            (f64::from(cx1), f64::from(cy1)),
            (f64::from(x), f64::from(y)),
        );
    }

    fn close(&mut self) {
        self.0.close_path();
    }
}
