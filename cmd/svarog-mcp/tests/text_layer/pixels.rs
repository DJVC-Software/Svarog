//! Ce qu'on lit de deux trames : combien de pixels d'une zone ont changé.
//!
//! Rien n'est jugé à l'œil ni contre une valeur de pixel attendue : le
//! fond et le texte passent par un encodeur avec pertes, dont la couleur
//! exacte dépend du ffmpeg du poste. On compare deux trames **du même
//! rendu ou du même fond**, et seul un écart franc compte.

use crate::machine::WIDTH;

/// Écart de luminance au-delà duquel un pixel a changé.
///
/// Relevé sur ce poste le 2026-09-30 (ffmpeg 9.0.1, libx264) : le fond
/// se relit à 80, le texte monte à 255, et deux trames du fond — d'un même
/// rendu comme de deux rendus — ne diffèrent d'aucun niveau sur l'image
/// entière. Le seuil laisse sa place au bruit d'un autre encodeur, et
/// reste sous l'écart d'un rendu noir (80) comme sous celui du texte.
const NOISE: u8 = 32;

/// Un rectangle de l'image, en pixels, bornes de fin exclues.
#[derive(Clone, Copy, Debug)]
pub struct Zone {
    /// Première colonne.
    pub left: usize,
    /// Colonne après la dernière.
    pub right: usize,
    /// Première ligne.
    pub top: usize,
    /// Ligne après la dernière.
    pub bottom: usize,
}

/// Le bloc du texte : 800 × 200 pixels autour du centre de l'image.
///
/// En Arial sur ce poste, le mot occupe les colonnes 630 à 1286 et les
/// lignes 480 à 599 (relevé le 2026-09-30) : le rectangle le contient
/// avec 70 pixels de marge sur les côtés et 40 en haut et en bas, pour
/// une autre des familles de `machine.rs`.
pub const TEXT: Zone = Zone {
    left: 560,
    right: 1360,
    top: 440,
    bottom: 640,
};

/// Le coin haut gauche, à plus de 150 pixels du bloc du texte dans les
/// deux directions : rien ne doit y bouger.
pub const FAR: Zone = Zone {
    left: 0,
    right: 400,
    top: 0,
    bottom: 200,
};

impl Zone {
    /// Le centre du rectangle, au pixel près.
    pub const fn centre(self) -> (usize, usize) {
        (
            usize::midpoint(self.left, self.right),
            usize::midpoint(self.top, self.bottom),
        )
    }
}

/// Les pixels de `zone` dont la luminance diffère de plus de [`NOISE`]
/// entre les trames `a` et `b`, de même taille.
pub fn differing(a: &[u8], b: &[u8], zone: Zone) -> usize {
    (zone.top..zone.bottom)
        .map(|row| {
            let from = row * WIDTH + zone.left;
            let to = row * WIDTH + zone.right;
            a[from..to]
                .iter()
                .zip(&b[from..to])
                .filter(|(x, y)| x.abs_diff(**y) > NOISE)
                .count()
        })
        .sum()
}

/// Le plus petit rectangle de l'image entière qui contient tous les
/// pixels dont la luminance diffère de plus de [`NOISE`] entre `a` et
/// `b` ; `None` si aucun ne diffère.
///
/// L'image entière, et non [`TEXT`] : un bloc posé ailleurs qu'au centre
/// déborderait de la zone, et c'est justement ce débord qui doit se voir.
pub fn changed(a: &[u8], b: &[u8]) -> Option<Zone> {
    a.iter()
        .zip(b)
        .enumerate()
        .filter(|(_, (x, y))| x.abs_diff(**y) > NOISE)
        .map(|(index, _)| (index % WIDTH, index / WIDTH))
        .fold(None, |zone, (column, row)| Some(grown(zone, column, row)))
}

/// `zone` agrandie jusqu'à contenir le pixel `(column, row)`.
fn grown(zone: Option<Zone>, column: usize, row: usize) -> Zone {
    let pixel = Zone {
        left: column,
        right: column + 1,
        top: row,
        bottom: row + 1,
    };
    zone.map_or(pixel, |zone| Zone {
        left: zone.left.min(column),
        right: zone.right.max(column + 1),
        top: zone.top.min(row),
        bottom: zone.bottom.max(row + 1),
    })
}
