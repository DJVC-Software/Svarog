//! Où tombe un point de l'image d'un clip dans le cadre, pour une échelle
//! et un décalage de `transform` (SV-396), axe par axe.
//!
//! **Le modèle du rendu** (`render/compile/image.rs`) : l'image est
//! d'abord ramenée dans le cadre sans déformer (`decrease`), puis mise à
//! l'échelle `S` centièmes, puis posée au centre du cadre et décalée de
//! `x`, `y` pixels. Un point à la fraction `u` de l'image tombe donc à
//! `F/2 + x + (u − ½)·D` pixels, où `D` est la taille de l'image ramenée
//! fois `S/100`.
//!
//! **Pas de bord noir** tant que l'image couvre le cadre (`D ≥ F`) et que
//! `|x| ≤ (D − F)/2`. Le rendu arrondit deux fois à l'entier (la taille de
//! l'image, puis sa place) : la portée garde deux pixels de marge.

/// La marge, en pixels, que la portée garde contre les arrondis du rendu.
const MARGIN: f64 = 2.0;

/// Un axe : la taille du cadre, et celle de l'image ramenée à l'échelle
/// 100, en pixels du cadre.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct Axis {
    /// La taille du cadre.
    pub(super) frame: f64,
    /// La taille de l'image ramenée dans le cadre.
    pub(super) fitted: f64,
}

/// Les deux axes, largeur puis hauteur, d'une image de `media` pixels
/// dans un cadre de `frame` pixels.
pub(super) fn axes(frame: (u32, u32), media: (u32, u32)) -> [Axis; 2] {
    let (width, height) = (f64::from(frame.0), f64::from(frame.1));
    let (wide, tall) = (f64::from(media.0.max(1)), f64::from(media.1.max(1)));
    let factor = (width / wide).min(height / tall);
    [
        Axis {
            frame: width,
            fitted: wide * factor,
        },
        Axis {
            frame: height,
            fitted: tall * factor,
        },
    ]
}

/// L'échelle entière, en centièmes, qui couvre le cadre sur les deux axes
/// puis l'agrandit de `zoom` centièmes.
pub(super) fn covering(axes: [Axis; 2], zoom: u16) -> f64 {
    let cover = axes
        .iter()
        .map(|axis| axis.frame / axis.fitted * 100.0)
        .fold(100.0_f64, f64::max);
    // Le centième au-dessus : une image un rien trop petite montrerait
    // une ligne noire.
    (cover * f64::from(zoom) / 100.0 - 1e-9).ceil()
}

impl Axis {
    /// Le décalage qui pose le point `subject` de l'image (fraction) au
    /// point `target` du cadre (fraction), à l'échelle `scale`.
    pub(super) fn offset(self, scale: f64, subject: f64, target: f64) -> f64 {
        target * self.frame - self.frame / 2.0 - (subject - 0.5) * self.shown(scale)
    }

    /// Le plus grand décalage, d'un côté ou de l'autre, qui ne montre
    /// aucun bord noir à l'échelle `scale`.
    pub(super) fn reach(self, scale: f64) -> f64 {
        ((self.shown(scale) - self.frame) / 2.0 - MARGIN).max(0.0)
    }

    /// Où le point `subject` de l'image tombe dans le cadre (fraction),
    /// à l'échelle `scale` et au décalage `offset`.
    pub(super) fn landing(self, scale: f64, subject: f64, offset: f64) -> f64 {
        (self.frame / 2.0 + offset + (subject - 0.5) * self.shown(scale)) / self.frame
    }

    /// La taille de l'image à l'échelle `scale`.
    fn shown(self, scale: f64) -> f64 {
        self.fitted * scale / 100.0
    }
}
