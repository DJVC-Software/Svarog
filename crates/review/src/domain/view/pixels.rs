//! Le passage entre le temps et les pixels de la vue : l'abscisse d'un
//! instant, ce que couvrent des pixels entiers, l'instant sous le pointeur.
//!
//! **L'abscisse se calcule exacte, puis s'arrondit une fois.** Convertir
//! l'instant en flottant avant de retrancher le bord gauche perdrait ce que
//! la différence garde. À 320 pixels par seconde, une trame à 25 i/s posée
//! après 10^5 s tombe à 12,5 pixels du bord au lieu de 12,8 si l'instant
//! passe par un `f32`, et après 10^12 s à 12,8125 s'il passe par un `f64`
//! (voir les épreuves).
//!
//! **Des pixels entiers font un temps exact.** À tout cran, un pixel vaut
//! un nombre entier de pas de 1/640 s : ce qu'un glissé couvre et l'instant
//! sous le pointeur restent sur la grille du bord gauche, sans arrondi.
//! L'aimantation part de là (`domain/snap.rs`) ; un instant qui aurait
//! transité par l'abscisse flottante n'y reviendrait pas exactement.

use svarog_timeline::Timecode;

use super::{GRID, Viewport};

impl Viewport {
    /// L'abscisse de `at`, en pixels depuis le bord gauche : négative
    /// avant lui, au-delà de la largeur après la fenêtre.
    ///
    /// Un `f32`, l'unité d'egui : une abscisse rendue en `f64` obligerait
    /// l'adaptateur à un second arrondi, et le flottant aurait deux
    /// adresses au lieu d'une.
    #[must_use]
    #[expect(
        clippy::cast_precision_loss,
        clippy::cast_possible_truncation,
        reason = "le seul arrondi du temps vers l'écran, fait sur la valeur exacte"
    )]
    pub fn x_of(&self, at: Timecode) -> f32 {
        // at = n/d s, le bord gauche start/640 s, un pixel 640/zoom pas :
        // x = (n·640 − start·d) / (d·640/zoom), en entiers. |n·640| < 2^73
        // et |start·d| < 2^95 : la différence tient dans un i128.
        let den = i128::from(at.den().get());
        let num = i128::from(at.num()) * i128::from(GRID) - i128::from(self.start) * den;
        let per_pixel = i128::from(self.per_pixel()) * den;
        (num as f64 / per_pixel as f64) as f32
    }

    /// Ce que couvrent `pixels` pixels à cette échelle, en arrière si
    /// `pixels` est négatif : un nombre entier de 1/640 s.
    #[must_use]
    pub fn span_of(&self, pixels: i32) -> Timecode {
        // |pixels| ≤ 2^31 et un pixel fait au plus 640 pas : le produit
        // tient dans un i64.
        ticks(i64::from(pixels) * self.per_pixel())
    }

    /// L'instant qui tombe `x` pixels après le bord gauche, avant lui si
    /// `x` est négatif : un nombre entier de 1/640 s.
    ///
    /// `None` quand l'instant ne s'écrit plus : au-delà de 10^16 s.
    #[must_use]
    pub fn time_at(&self, x: i32) -> Option<Timecode> {
        let offset = i64::from(x) * self.per_pixel();
        Some(ticks(self.start.checked_add(offset)?))
    }
}

/// `count` pas de grille, en secondes.
fn ticks(count: i64) -> Timecode {
    // `Timecode::new` ne refuse qu'un dénominateur nul, et GRID ne l'est
    // pas : le zéro de repli n'est jamais rendu.
    Timecode::new(count, GRID).unwrap_or(Timecode::ZERO)
}
