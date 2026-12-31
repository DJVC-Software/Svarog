//! L'échelle de la vue : quelle part de la timeline elle montre, à combien
//! de pixels par seconde, et à quelle abscisse tombe chaque instant
//! (SV-242).
//!
//! Pur : ni egui, ni serveur. L'adaptateur arrondit en pixels entiers ce
//! qu'egui lui donne — largeur, défilement, position du pointeur — et ne
//! reçoit en retour qu'une abscisse, par [`Viewport::x_of`] : le seul
//! endroit du crate où un instant devient un flottant. Dans l'autre sens,
//! des pixels entiers deviennent un temps exact sur la grille de 1/640 s,
//! par [`Viewport::span_of`] et [`Viewport::time_at`] : ce qu'un glissé
//! couvre, et l'instant sous le pointeur. Ce passage vit dans `pixels.rs`.
//!
//! **Des crans, pas un zoom continu.** L'échelle va de 1 à 640 pixels par
//! seconde par crans qui divisent tous 640 : un pixel y vaut toujours un
//! nombre entier de 1/640 s. Le bord gauche se tient donc sur une grille de
//! 1/640 s, gardé comme un entier de pas, et ni défiler ni zoomer ne l'en
//! fait sortir. Un zoom continu ferait grandir son dénominateur à chaque
//! geste, jusqu'au débordement ; ici rien n'est arrondi, et l'instant sous
//! le pointeur reste exactement sous lui d'un cran à l'autre. Un cran qui
//! ne diviserait pas 640 tronquerait son pixel : 3 pixels par seconde en
//! feraient 3,0047.
//!
//! **Le bord gauche reste dans ce que la scène porte** ([`Extent`]) :
//! jamais avant le dernier pas de grille qui ne suit pas son début, jamais
//! après le dernier qui ne dépasse pas sa fin. Ce n'est pas `[0, durée]` :
//! le domaine admet un élément posé avant zéro, et un marqueur posé après
//! la fin du dernier clip, que la durée du serveur ne compte pas. Borné à
//! la durée, le bord gauche ne les atteindrait jamais. Une timeline vide ne
//! défile pas. La largeur n'entre pas dans cette borne, pour qu'élargir la
//! fenêtre ne déplace rien : la fin de la scène peut venir jusqu'au bord
//! gauche.

mod pixels;
#[cfg(test)]
mod tests;

use svarog_timeline::{TimeRange, Timecode};

/// Les pas de la grille du bord gauche, par seconde. Chaque cran de
/// [`STEPS`] le divise.
const GRID: u32 = 640;

/// Les crans d'échelle, en pixels par seconde, du plus loin au plus près.
const STEPS: [u32; 10] = [1, 2, 5, 10, 20, 40, 80, 160, 320, 640];

/// Le cran d'une vue neuve : l'échelle des critères de SV-242, « 12 pixels
/// à 40 pixels par seconde ».
const FIRST_ZOOM: u32 = 40;

/// Ce que la vue peut parcourir : du plus tôt au plus tard de ce que la
/// scène porte (`Scene::extent`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Extent {
    /// Le plus tôt : zéro, ou le début d'un élément posé avant.
    pub start: Timecode,
    /// Le plus tard : la fin de la timeline, ou un marqueur posé après.
    pub end: Timecode,
}

/// Un cran de zoom.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ZoomStep {
    /// Plus de pixels par seconde.
    In,
    /// Moins de pixels par seconde.
    Out,
}

/// Ce que la vue montre de la timeline : l'instant de son bord gauche et
/// son échelle.
///
/// Une vue neuve commence à zéro, à 40 pixels par seconde.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Viewport {
    /// L'instant du bord gauche, en pas de 1/640 s ; négatif devant un
    /// élément posé avant zéro.
    start: i64,
    /// Pixels par seconde, l'un des [`STEPS`].
    zoom: u32,
}

impl Default for Viewport {
    fn default() -> Self {
        Self {
            start: 0,
            zoom: FIRST_ZOOM,
        }
    }
}

impl Viewport {
    /// L'intervalle que montre la vue sur `width` pixels : du bord gauche
    /// à `width` pixels plus loin.
    ///
    /// `None` quand la vue ne montre rien : une largeur nulle, ou une fin
    /// qu'un instant n'écrit plus — le bord gauche au-delà de 10^16 s.
    #[must_use]
    pub fn visible(&self, width: u32) -> Option<TimeRange> {
        // `Timecode::new` ne refuse qu'un dénominateur nul, et GRID ne l'est
        // pas ; `TimeRange::new` refuse l'intervalle vide d'une largeur
        // nulle, et la fin qui déborde.
        let start = Timecode::new(self.start, GRID).ok()?;
        let span = Timecode::new(i64::from(width) * self.per_pixel(), GRID).ok()?;
        TimeRange::new(start, span).ok()
    }

    /// La vue décalée de `pixels` vers la fin de la timeline, ou vers son
    /// début si `pixels` est négatif, le bord gauche retenu dans `extent`.
    #[must_use]
    pub fn scrolled(self, pixels: i32, extent: Extent) -> Self {
        let start = self
            .start
            .saturating_add(i64::from(pixels) * self.per_pixel());
        let (first, last) = bounds(extent);
        Self {
            start: start.clamp(first, last),
            ..self
        }
    }

    /// La vue au cran voisin, l'instant qui tombe `pointer` pixels après le
    /// bord gauche restant sous le pointeur.
    ///
    /// Au bout de l'échelle, le cran ne change pas. Le bord gauche reste
    /// dans `extent` : dézoomer près de son début l'y ramène, et l'instant
    /// sous le pointeur glisse alors.
    #[must_use]
    pub fn zoomed(self, step: ZoomStep, pointer: u32, extent: Extent) -> Self {
        let pointer = i64::from(pointer);
        let under = self.start.saturating_add(pointer * self.per_pixel());
        let zoomed = Self {
            start: 0,
            zoom: neighbour(self.zoom, step),
        };
        let start = under.saturating_sub(pointer * zoomed.per_pixel());
        let (first, last) = bounds(extent);
        Self {
            start: start.clamp(first, last),
            ..zoomed
        }
    }

    /// Les pas de grille que couvre un pixel à cette échelle.
    fn per_pixel(self) -> i64 {
        i64::from(GRID / self.zoom)
    }
}

/// Le cran voisin de `zoom` dans la direction de `step`, ou `zoom` lui-même
/// au bout de l'échelle.
fn neighbour(zoom: u32, step: ZoomStep) -> u32 {
    let found = match step {
        ZoomStep::In => STEPS.iter().find(|&&each| each > zoom),
        ZoomStep::Out => STEPS.iter().rev().find(|&&each| each < zoom),
    };
    found.copied().unwrap_or(zoom)
}

/// Les pas de grille entre lesquels va le bord gauche : du dernier qui ne
/// suit pas le début de `extent` au dernier qui ne dépasse pas sa fin.
///
/// Le premier ne vaut jamais plus que le second, ce qui permet `clamp`
/// sans panique : une fin d'avant le début ne vaut pas plus qu'une scène
/// vide.
fn bounds(extent: Extent) -> (i64, i64) {
    let first = floor(extent.start);
    (first, floor(extent.end).max(first))
}

/// Le dernier pas de grille qui ne suit pas `at`. Au-delà de ±`i64::MAX`
/// pas, plus de 10^16 s, il s'arrête avant.
fn floor(at: Timecode) -> i64 {
    let ticks = (i128::from(at.num()) * i128::from(GRID)).div_euclid(i128::from(at.den().get()));
    let held = ticks.clamp(i128::from(i64::MIN), i128::from(i64::MAX));
    // Ramené dans les bornes d'un i64 la ligne d'avant : la conversion ne
    // peut pas échouer.
    i64::try_from(held).unwrap_or_default()
}
