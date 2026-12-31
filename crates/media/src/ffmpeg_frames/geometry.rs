//! D'une classe de résolution ([`FrameSize`]) aux pixels que ffmpeg rend.
//!
//! `Native` est la source telle quelle. `Proxy` est la hauteur du proxy de
//! docs/INGENIERIE.md § 4.3 (540 lignes), `Thumbnail` la largeur des
//! vignettes de SV-057 (320 colonnes) ; l'autre dimension suit le rapport
//! de la source, arrondie à l'entier pair supérieur — un encodeur ou un
//! sous-échantillonnage 4:2:0 refuse une dimension impaire, et la trame
//! d'aperçu doit avoir celles du proxy qu'on encodera. Une source plus
//! petite que la classe demandée n'est jamais agrandie : agrandir n'ajoute
//! aucune information et coûte quatre octets par pixel inventé.
//!
//! **Ces trois classes se calculent sur les dimensions de la source**, et
//! c'est pourquoi l'aperçu d'une **timeline** ne les emploie pas : une
//! timeline n'a pas de source, et qui la monte raisonne en pixels de son
//! cadre. L'arrondi pair de [`scaled`] ne vaut pas davantage là-bas : il
//! est ici pour un proxy qu'on **encode**, et une trame qui part en RGBA
//! brut sur un tuyau n'a pas cette contrainte.

use crate::frame::{FrameLayout, FrameSize, PixelFormat};

/// Hauteur d'une trame `Proxy` : celle du proxy 540p (§ 4.3, levier 1).
const PROXY_HEIGHT: u32 = 540;

/// Largeur d'une trame `Thumbnail` : celle des vignettes (SV-057).
const THUMBNAIL_WIDTH: u32 = 320;

/// Disposition RGBA de la trame à rendre pour `size`, d'une source de
/// `width × height` pixels.
pub(crate) fn layout(size: FrameSize, width: u32, height: u32) -> FrameLayout {
    let (width, height) = match size {
        FrameSize::Native => (width, height),
        FrameSize::Proxy if height <= PROXY_HEIGHT => (width, height),
        FrameSize::Proxy => (scaled(width, PROXY_HEIGHT, height), PROXY_HEIGHT),
        FrameSize::Thumbnail if width <= THUMBNAIL_WIDTH => (width, height),
        FrameSize::Thumbnail => (THUMBNAIL_WIDTH, scaled(height, THUMBNAIL_WIDTH, width)),
    };
    FrameLayout {
        width,
        height,
        format: PixelFormat::Rgba8,
    }
}

/// `side × target / other`, arrondi au plus proche puis à l'entier pair
/// supérieur. En `u64` : `u32 × u32` ne tient pas dans `u32`.
///
/// `other` ne peut pas être nul : l'appelant ne divise que par la dimension
/// qui dépasse la classe demandée.
fn scaled(side: u32, target: u32, other: u32) -> u32 {
    let other = u64::from(other);
    let rounded = (u64::from(side) * u64::from(target) * 2 + other) / (other * 2);
    let even = rounded.div_ceil(2) * 2;
    // `target < other`, donc le résultat est plus petit que `side` et tient
    // dans `u32` ; saturer le dit sans arithmétique qui panique.
    u32::try_from(even).unwrap_or(u32::MAX)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn dimensions(size: FrameSize, width: u32, height: u32) -> (u32, u32) {
        let layout = layout(size, width, height);
        (layout.width, layout.height)
    }

    #[test]
    fn native_keeps_the_source_dimensions_in_rgba() {
        let layout = layout(FrameSize::Native, 1920, 1080);
        assert_eq!((layout.width, layout.height), (1920, 1080));
        assert_eq!(layout.format, PixelFormat::Rgba8);
        assert_eq!(dimensions(FrameSize::Native, 3840, 2160), (3840, 2160));
    }

    #[test]
    fn proxy_is_540_lines_at_the_source_ratio() {
        assert_eq!(dimensions(FrameSize::Proxy, 1920, 1080), (960, 540));
        assert_eq!(dimensions(FrameSize::Proxy, 3840, 2160), (960, 540));
        assert_eq!(dimensions(FrameSize::Proxy, 1280, 720), (960, 540));
        // 4:3 : 720 colonnes.
        assert_eq!(dimensions(FrameSize::Proxy, 1440, 1080), (720, 540));
    }

    #[test]
    fn thumbnail_is_320_columns_at_the_source_ratio() {
        assert_eq!(dimensions(FrameSize::Thumbnail, 1920, 1080), (320, 180));
        assert_eq!(dimensions(FrameSize::Thumbnail, 3840, 2160), (320, 180));
        assert_eq!(dimensions(FrameSize::Thumbnail, 1280, 720), (320, 180));
        // Portrait : 320 × 568,9 → 570.
        assert_eq!(dimensions(FrameSize::Thumbnail, 1080, 1920), (320, 570));
    }

    #[test]
    fn the_scaled_side_is_rounded_to_the_next_even_pixel() {
        // 1366 × 540 / 768 = 960,47 → 960 ; 1280 × 540 / 1024 = 675 → 676.
        assert_eq!(dimensions(FrameSize::Proxy, 1366, 768), (960, 540));
        assert_eq!(dimensions(FrameSize::Proxy, 1280, 1024), (676, 540));
        // 320 × 240 / 427 = 179,86 → 180 ; 320 × 3 / 7 = 137,14 → 138.
        assert_eq!(dimensions(FrameSize::Thumbnail, 427, 240), (320, 180));
        assert_eq!(dimensions(FrameSize::Thumbnail, 700, 300), (320, 138));
    }

    #[test]
    fn a_source_smaller_than_the_class_is_never_enlarged() {
        assert_eq!(dimensions(FrameSize::Proxy, 640, 480), (640, 480));
        assert_eq!(dimensions(FrameSize::Proxy, 960, 540), (960, 540));
        assert_eq!(dimensions(FrameSize::Thumbnail, 320, 180), (320, 180));
        assert_eq!(dimensions(FrameSize::Thumbnail, 160, 120), (160, 120));
    }
}
