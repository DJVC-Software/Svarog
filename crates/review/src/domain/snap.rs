//! L'aimantation d'un instant tiré à la souris (SV-242).
//!
//! Pur : ni egui, ni serveur. Le geste donne un instant brut, sur la grille
//! de 1/640 s de la vue ; l'aimant rend l'instant que le relâchement
//! proposera au serveur, et que l'aperçu montre.
//!
//! **Toujours sur une trame.** Depuis SV-266, toute position, borne ou
//! durée d'un clip est un multiple de la durée d'une trame de la cadence du
//! projet, et le serveur refuse le reste en `off_frame`. Un instant brut
//! tombe presque toujours entre deux trames : 12 pixels à 40 pixels par
//! seconde depuis 6 s font 63/10 s, 151,2 trames à 24 i/s. L'aimant rend la
//! trame la plus proche, et la cadence est celle que le serveur publie
//! (`Scene::frame_rate`), jamais une constante d'ici : 24/1 écrit en dur
//! se ferait refuser chaque relâchement sur un projet à 24000/1001.
//!
//! **Une cible à portée l'emporte sur la trame.** Les bords voisins sur la
//! même piste et la tête de lecture tiennent l'instant à six pixels ou
//! moins, la plus proche d'abord, la plus précoce à égalité ; puis la cible
//! retenue passe elle aussi à la trame la plus proche. Un projet ouvert
//! malgré ses violations peut porter un bord hors trame : pris tel quel,
//! il serait refusé au relâchement. Six pixels, c'est aussi la distance
//! en deçà de laquelle egui tient un geste pour un clic (`max_click_dist`
//! d'egui 0.36) : un glissé plus court ne déplace rien, il sélectionne.
//!
//! **À égalité, la trame suivante.** À 25 i/s, 12 pixels à 40 pixels par
//! seconde font 3/10 s, 7,5 trames : un glissé en pixels entiers tombe sur
//! de telles égalités, et il faut un gagnant. La règle est ⌊x + 1/2⌋, vers
//! la fin de la timeline des deux côtés de zéro : −7,5 trames donnent −7.

#[cfg(test)]
mod tests;

use svarog_timeline::{Error, FrameRate, Operation, Timecode};

use super::view::Viewport;

/// La portée de l'aimant, en pixels.
const REACH: i32 = 6;

/// Ce qui aimante un instant tiré : la grille des trames du projet, et ce
/// que valent six pixels à l'échelle de la vue.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Magnet {
    rate: FrameRate,
    /// Six pixels, en temps, sur la grille de la vue.
    reach: Timecode,
}

impl Magnet {
    /// L'aimant des trames de `rate`, à l'échelle de `view`.
    #[must_use]
    pub fn new(rate: FrameRate, view: Viewport) -> Self {
        Self {
            rate,
            reach: view.span_of(REACH),
        }
    }

    /// L'instant où se pose `raw` : la plus proche des `targets` à six
    /// pixels ou moins, sinon `raw` lui-même ; puis la trame la plus
    /// proche de cet instant.
    ///
    /// # Errors
    ///
    /// [`Error::Overflow`] si l'écart à une cible, ou la trame, ne s'écrit
    /// pas dans un instant.
    pub fn snap(&self, raw: Timecode, targets: &[Timecode]) -> Result<Timecode, Error> {
        let held = targets.iter().try_fold(None, |best, &target| {
            let gap = gap(raw, target)?;
            let near = (gap <= self.reach).then_some((gap, target));
            // Le plus petit couple : l'écart le plus court, puis l'instant
            // le plus précoce.
            Ok::<_, Error>(best.into_iter().chain(near).min())
        })?;
        nearest_frame(held.map_or(raw, |(_, target)| target), self.rate)
    }
}

/// L'écart entre deux instants, sans signe.
fn gap(one: Timecode, other: Timecode) -> Result<Timecode, Error> {
    if one <= other {
        other.checked_sub(one)
    } else {
        one.checked_sub(other)
    }
}

/// La trame la plus proche de `at` à la cadence `rate`, la suivante à
/// égalité.
///
/// `at` vaut n/d s et la cadence p/q i/s : `at` compte np/(dq) trames, et
/// ⌊np/(dq) + 1/2⌋ = ⌊(2np + dq) / (2dq)⌋. En `i128`, |2np| < 2^97 et
/// 2dq < 2^65 ; `div_euclid` arrondit vers le bas des deux côtés de zéro,
/// là où `/` tronquerait vers zéro.
pub(super) fn nearest_frame(at: Timecode, rate: FrameRate) -> Result<Timecode, Error> {
    let (n, d) = (i128::from(at.num()), i128::from(at.den().get()));
    let (p, q) = (i128::from(rate.num().get()), i128::from(rate.den().get()));
    let frame = (2 * n * p + d * q).div_euclid(2 * d * q);
    let frame = i64::try_from(frame).map_err(|_| Error::Overflow {
        operation: Operation::FramesAt(at, rate),
    })?;
    Timecode::from_frames(frame, rate)
}
