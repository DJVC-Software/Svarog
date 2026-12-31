//! L'algèbre du modèle (SV-458) : Cholesky, sa solution, son inverse et
//! son déterminant ; la validation croisée en forme fermée contre des
//! ajustements refaits un post à la fois ; le balayage de Woodbury contre
//! des factorisations refaites.

use crate::insight::engine::Factor;
use crate::insight::engine::model::algebra::cholesky;
use crate::insight::engine::model::design::{Class, Design, Role};
use crate::insight::engine::model::product::dot;
use crate::insight::engine::model::state::{Step, problem};

use super::fdr::Draw;

/// `Bᵀ B + I`, définie positive, `size × size`.
fn positive(size: usize, seed: u64) -> Vec<f64> {
    let mut draw = Draw(seed);
    let b: Vec<f64> = (0..size * size).map(|_| draw.normal()).collect();
    let mut a = vec![0.0; size * size];
    for i in 0..size {
        for j in 0..size {
            a[i * size + j] = (0..size)
                .map(|r| b[r * size + i] * b[r * size + j])
                .sum::<f64>();
        }
        a[i * size + i] += 1.0;
    }
    a
}

fn times(a: &[f64], x: &[f64]) -> Vec<f64> {
    let n = x.len();
    (0..n).map(|i| dot(&a[i * n..(i + 1) * n], x)).collect()
}

#[test]
fn cholesky_solves_a_known_system() -> Result<(), String> {
    let a = [4.0, 2.0, 0.0, 2.0, 5.0, 1.0, 0.0, 1.0, 3.0];
    let factor = cholesky(&a, 3).ok_or("définie positive")?;
    let mut x = vec![2.0, -1.0, 4.0];
    factor.solve(&mut x);
    let back = times(&a, &x);
    for (got, want) in back.iter().zip([2.0, -1.0, 4.0]) {
        assert!((got - want).abs() < 1e-12, "{back:?}");
    }
    Ok(())
}

#[test]
fn the_inverse_times_the_matrix_is_the_identity() -> Result<(), String> {
    let size = 30;
    let a = positive(size, 7);
    let inverse = cholesky(&a, size).ok_or("définie positive")?.inverse();
    for j in 0..size {
        let column: Vec<f64> = (0..size).map(|i| inverse[i * size + j]).collect();
        let unit = times(&a, &column);
        for (i, value) in unit.iter().enumerate() {
            let want = if i == j { 1.0 } else { 0.0 };
            assert!((value - want).abs() < 1e-9, "({i}, {j}) : {value}");
        }
    }
    Ok(())
}

#[test]
fn the_log_determinant_is_that_of_the_matrix() -> Result<(), String> {
    // det [[4, 2], [2, 5]] = 16.
    let factor = cholesky(&[4.0, 2.0, 2.0, 5.0], 2).ok_or("définie positive")?;
    assert!((factor.log_det() - 16.0_f64.ln()).abs() < 1e-12);
    Ok(())
}

#[test]
fn a_matrix_that_is_not_positive_is_refused() {
    assert!(cholesky(&[1.0, 2.0, 2.0, 1.0], 2).is_none());
    assert!(cholesky(&[1.0, 0.0, 0.0], 2).is_none(), "taille fausse");
}

/// Une matrice de 30 posts : l'ordonnée, deux niveaux d'un facteur et
/// deux d'un autre, posés au hasard.
fn small() -> Design {
    let mut draw = Draw(11);
    let mut design = Design::default();
    let mut members = [Vec::new(), Vec::new(), Vec::new(), Vec::new()];
    for post in 0..30 {
        design.rows.push(Vec::new());
        design.samples.push(post);
        design.y.push(draw.normal());
        members[usize::from(draw.next() < 0.5)].push(post);
        members[2 + usize::from(draw.next() < 0.4)].push(post);
    }
    design.add(Class::Free, Role::Intercept, (0..30).collect());
    let [a, b, c, d] = members;
    for (factor, list) in [(Factor::Hook, a), (Factor::Hook, b)] {
        design.add(Class::Main(factor), Role::Absent(factor), list);
    }
    for (factor, list) in [(Factor::Format, c), (Factor::Format, d)] {
        design.add(Class::Main(factor), Role::Rare(factor), list);
    }
    design
}

#[test]
fn the_closed_form_leave_one_out_is_the_refit_without_each_post() -> Result<(), String> {
    let design = small();
    let diagonal = [1e-6, 2.0, 2.0, 5.0, 5.0];
    let full = problem(&design);
    let state = full.state(&diagonal).ok_or("ajustement")?;
    let press = full.score(&state).press;
    let mut brute = 0.0;
    for out in 0..design.rows.len() {
        let mut fewer = design.clone();
        fewer.rows.remove(out);
        fewer.y.remove(out);
        let refit = problem(&fewer).state(&diagonal).ok_or("ajustement")?;
        let predicted: f64 = design.rows[out].iter().map(|j| refit.beta[*j]).sum();
        brute += (design.y[out] - predicted).powi(2);
    }
    assert!(
        (press - brute).abs() < 1e-9 * brute,
        "{press} contre {brute}"
    );
    Ok(())
}

#[test]
fn a_woodbury_scan_is_the_fit_refactored_at_each_penalty() -> Result<(), String> {
    let design = small();
    let base = [1e-6, 0.5, 0.5, 5.0, 5.0];
    let full = problem(&design);
    let state = full.state(&base).ok_or("ajustement")?;
    let step = Step {
        columns: vec![1, 2],
        weights: vec![1.0, 4.0],
        leverage: true,
    };
    let amounts = [0.0, 1.5, 30.0];
    for (amount, scanned) in amounts.iter().zip(full.scan(&state, &step, &amounts)) {
        let scanned = scanned.ok_or("balayage")?;
        let mut shifted = base;
        shifted[1] += amount;
        shifted[2] += 4.0 * amount;
        let fresh = full.score(&full.state(&shifted).ok_or("ajustement")?);
        for (got, want) in [
            (scanned.press, fresh.press),
            (scanned.rss, fresh.rss),
            (scanned.freedom, fresh.freedom),
            (scanned.explained, fresh.explained),
            (scanned.log_det, fresh.log_det),
        ] {
            assert!((got - want).abs() < 1e-9, "{amount} : {got} contre {want}");
        }
    }
    Ok(())
}
