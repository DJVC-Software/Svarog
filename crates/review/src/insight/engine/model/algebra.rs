//! L'algèbre du modèle (SV-458) : la décomposition de Cholesky d'une
//! matrice symétrique définie positive, et ce qu'on en tire, une solution,
//! l'inverse et le logarithme du déterminant.
//!
//! **Écrite ici plutôt que prise à une crate** : le modèle ne demande
//! qu'une matrice de quelques centaines de lignes, pleine et symétrique,
//! factorisée quelques dizaines de fois par analyse. Cholesky en tient
//! en trente lignes, sans pivot (une matrice ridge `XᵀX + Λ` à `Λ`
//! strictement positive est définie positive) ; `nalgebra` ou `faer`
//! tireraient des dizaines de milliers de lignes pour ça.
//!
//! Les matrices sont rangées par lignes, `size × size` cases. Chaque boucle
//! intérieure est un produit scalaire de deux tranches contiguës, que le
//! compilateur vectorise.

use super::product::dot;

/// Le facteur de Cholesky `L` d'une matrice `A = L Lᵀ`, triangulaire
/// inférieur, rangé par lignes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Cholesky {
    size: usize,
    lower: Vec<f64>,
}

/// Le facteur de Cholesky de `matrix`, `size × size` par lignes ; rien si
/// elle n'est pas définie positive (un pivot nul ou négatif), ou si sa
/// taille ne va pas.
pub(crate) fn cholesky(matrix: &[f64], size: usize) -> Option<Cholesky> {
    if matrix.len() != size * size {
        return None;
    }
    let mut lower = vec![0.0; size * size];
    for row in 0..size {
        for column in 0..=row {
            let (done, current) = lower.split_at_mut(row * size);
            // La ligne `column` est faite (ou est la ligne courante elle-même).
            let other = if column == row {
                &current[..column]
            } else {
                &done[column * size..column * size + column]
            };
            let sum = matrix[row * size + column] - dot(&current[..column], other);
            if column == row {
                if !(sum > 0.0 && sum.is_finite()) {
                    return None;
                }
                current[column] = sum.sqrt();
            } else {
                current[column] = sum / done[column * size + column];
            }
        }
    }
    Some(Cholesky { size, lower })
}

impl Cholesky {
    /// Résout `A x = b` en place.
    pub(crate) fn solve(&self, b: &mut [f64]) {
        let n = self.size;
        // L z = b, de haut en bas.
        for row in 0..n.min(b.len()) {
            let line = &self.lower[row * n..row * n + row];
            b[row] = (b[row] - dot(line, &b[..row])) / self.lower[row * n + row];
        }
        // Lᵀ x = z, de bas en haut.
        for row in (0..n.min(b.len())).rev() {
            let (head, tail) = b.split_at_mut(row + 1);
            let column = tail.iter().enumerate();
            let known: f64 = column
                .map(|(gap, x)| self.lower[(row + 1 + gap) * n + row] * x)
                .sum();
            head[row] = (head[row] - known) / self.lower[row * n + row];
        }
    }

    /// L'inverse `A⁻¹`, pleine et symétrique, rangée par lignes.
    ///
    /// La ligne `j` de `U = L⁻ᵀ` est la colonne `j` de `L⁻¹`, la solution
    /// de `L x = e_j`, nulle avant `j` ; puis `A⁻¹ = U Uᵀ`.
    pub(crate) fn inverse(&self) -> Vec<f64> {
        let n = self.size;
        let mut upper = vec![0.0; n * n];
        for start in 0..n {
            let line = &mut upper[start * n..(start + 1) * n];
            for row in start..n {
                let seed = if row == start { 1.0 } else { 0.0 };
                let known = &self.lower[row * n + start..row * n + row];
                let sum = seed - dot(known, &line[start..row]);
                line[row] = sum / self.lower[row * n + row];
            }
        }
        let mut inverse = vec![0.0; n * n];
        for i in 0..n {
            for j in 0..=i {
                // U est nulle avant la diagonale : rien à sommer avant `i`.
                let value = dot(
                    &upper[i * n + i..(i + 1) * n],
                    &upper[j * n + i..(j + 1) * n],
                );
                inverse[i * n + j] = value;
                inverse[j * n + i] = value;
            }
        }
        inverse
    }

    /// `vᵀ A⁻¹ v = ‖L⁻¹ v‖²`, par la seule descente : la moitié d'une
    /// solution. `v` est rendu transformé.
    pub(crate) fn spread(&self, v: &mut [f64]) -> f64 {
        let n = self.size;
        for row in 0..n.min(v.len()) {
            let line = &self.lower[row * n..row * n + row];
            v[row] = (v[row] - dot(line, &v[..row])) / self.lower[row * n + row];
        }
        dot(v, v)
    }

    /// `ln det A = 2 Σ ln Lᵢᵢ`.
    pub(crate) fn log_det(&self) -> f64 {
        (0..self.size)
            .map(|i| 2.0 * self.lower[i * self.size + i].ln())
            .sum()
    }
}
