//! Ce que la molette laisse d'une image à l'autre, sans egui : les
//! fractions de pixel, et les fractions de cran de zoom.

use super::Wheel;

/// Le logarithme d'un cran de molette sous Ctrl, avec les réglages
/// d'egui : 40 points par ligne, 1/200 par point.
const NOTCH: f32 = 0.2;

/// Ce que `wheel` rend de chaque image de `points`, dans l'ordre.
fn pixels(wheel: &mut Wheel, points: &[f32]) -> Vec<i32> {
    points.iter().map(|&each| wheel.pixels(each)).collect()
}

/// Ce que `wheel` rend de chaque image dont le facteur a pour logarithme
/// l'un de `logs`, dans l'ordre.
fn steps(wheel: &mut Wheel, logs: &[f32]) -> Vec<i32> {
    logs.iter()
        .map(|&log| wheel.steps(log.exp(), NOTCH))
        .collect()
}

/// Les mutations qu'il tue, dans `window/input.rs` : chaque image arrondie
/// au plus proche sans garder le reste (3 et 3), ou tronquée sans le
/// garder (2 et 2) ; le reste gardé mais jamais décompté.
#[test]
fn a_fraction_of_a_pixel_waits_for_the_next_frame() {
    let mut wheel = Wheel::default();
    assert_eq!(pixels(&mut wheel, &[2.5, 2.5, 2.5, 2.5]), [2, 3, 2, 3]);
    assert_eq!(pixels(&mut wheel, &[-2.5, -2.5]), [-2, -3]);
}

/// Un cran de molette dont la somme tombe un rien sous le cran fait un cran
/// de zoom, et un seul.
///
/// Les mutations qu'il tue : les crans tronqués au lieu d'arrondis, qui
/// n'en rendent aucun ; un cran par image où le facteur bouge, qui en rend
/// quatre.
#[test]
fn one_notch_spread_over_frames_zooms_one_step() {
    let mut wheel = Wheel::default();
    let notch = [0.06, 0.06, 0.06, 0.019_9];
    assert_eq!(steps(&mut wheel, &notch), [0, 1, 0, 0]);
    let back = notch.map(|log| -log);
    assert_eq!(steps(&mut wheel, &back), [0, -1, 0, 0]);
}

/// Un cran rendu est décompté du reste, entier : ce qui en dépasse
/// attend, et ce qui manque se rattrape.
///
/// Les mutations qu'il tue : le reste gardé sans décompter le cran rendu,
/// qui en rend un deuxième à 0,2 ; le reste remis à zéro après un cran,
/// qui en rend un deuxième à 0,14.
#[test]
fn a_step_taken_counts_a_whole_notch_off_the_remainder() {
    let mut wheel = Wheel::default();
    assert_eq!(steps(&mut wheel, &[0.09, 0.02, 0.09, 0.05]), [0, 1, 0, 0]);
}

/// Un facteur nul, puis un cran : le cran se fait ; des points infinis,
/// puis quatre : les quatre passent.
///
/// La mutation qu'il tue : l'infini gardé en reste, qui rend un nombre
/// saturé, puis plus rien à jamais.
#[test]
fn a_zero_factor_or_infinite_points_move_nothing_and_spoil_nothing() {
    let mut wheel = Wheel::default();
    assert_eq!(wheel.steps(0.0, NOTCH), 0);
    assert_eq!(steps(&mut wheel, &[NOTCH]), [1]);
    let mut wheel = Wheel::default();
    assert_eq!(wheel.pixels(f32::INFINITY), 0);
    assert_eq!(pixels(&mut wheel, &[4.0]), [4]);
}
