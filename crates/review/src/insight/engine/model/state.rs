//! Un ajustement ridge et ce qu'il coûte de changer une pénalité
//! (SV-458).
//!
//! Pour des pénalités `Λ` données, [`Problem::state`] factorise
//! `A = XᵀX + Λ` et en tire `β = A⁻¹ Xᵀy`, les valeurs ajustées et les
//! leviers `hᵢᵢ = xᵢᵀ A⁻¹ xᵢ`. La validation croisée « un post à la fois »
//! en sort **sans refaire un seul ajustement** : le résidu qu'aurait eu le
//! post `i` hors de l'ajustement est `eᵢ / (1 − hᵢᵢ)` (statistique PRESS,
//! Allen 1974), exacte pour une régression ridge.
//!
//! Essayer douze pénalités d'une famille ne refait pas douze
//! factorisations : [`Problem::scan`] part d'un état où la famille est à
//! la plus petite et lui ajoute `Δ` sur ses `k` colonnes par la formule de
//! Woodbury, `(A + E D Eᵀ)⁻¹ = S − S E (D⁻¹ + Eᵀ S E)⁻¹ Eᵀ S`. Chaque essai
//! coûte une matrice `k × k`, pas `p × p`. Comme `Δ ≥ 0`, la pénalité ne
//! fait que monter et la formule reste stable.

use super::algebra::cholesky;
use super::design::Design;
use super::product::dot;

/// La matrice et ce qui ne change pas d'un ajustement à l'autre.
#[derive(Debug)]
pub(crate) struct Problem<'a> {
    pub design: &'a Design,
    /// `XᵀX`, `p × p` par lignes : des comptes de posts.
    pub gram: Vec<f64>,
    pub xty: Vec<f64>,
}

/// Un ajustement.
#[derive(Clone, Debug)]
pub(crate) struct State {
    /// `A⁻¹`, `p × p` par lignes.
    pub inverse: Vec<f64>,
    pub beta: Vec<f64>,
    pub fitted: Vec<f64>,
    pub leverage: Vec<f64>,
    pub log_det: f64,
}

/// Ce qu'un ajustement vaut.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Score {
    /// La somme des carrés des résidus « un post à la fois ».
    pub press: f64,
    /// Le carré du résidu « un post à la fois » de chaque post, pour
    /// comparer deux ajustements post à post.
    pub squares: Vec<f64>,
    pub rss: f64,
    /// Les degrés de liberté effectifs, `tr(H) = Σ hᵢᵢ`.
    pub freedom: f64,
    /// `yᵀ X β`, pour la vraisemblance marginale.
    pub explained: f64,
    /// `ln det A`.
    pub log_det: f64,
}

/// Les colonnes dont la pénalité monte ensemble, et de combien chacune
/// pour un pas de 1 (une interaction monte quatre fois plus vite).
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Step {
    pub columns: Vec<usize>,
    pub weights: Vec<f64>,
    /// Faux quand seule la vraisemblance marginale compte : ni leviers ni
    /// PRESS, le plus cher d'un balayage.
    pub leverage: bool,
}

/// Le problème de `design` : `XᵀX` et `Xᵀy` comptés ligne à ligne.
pub(crate) fn problem(design: &Design) -> Problem<'_> {
    let p = design.columns.len();
    let mut gram = vec![0.0; p * p];
    let mut xty = vec![0.0; p];
    for (row, y) in design.rows.iter().zip(&design.y) {
        for a in row {
            xty[*a] += y;
            for b in row {
                gram[a * p + b] += 1.0;
            }
        }
    }
    Problem { design, gram, xty }
}

impl Problem<'_> {
    /// L'ajustement aux pénalités `diagonal`, une par colonne ; rien si
    /// `A` n'est pas définie positive (une pénalité nulle sur des colonnes
    /// liées).
    pub(crate) fn state(&self, diagonal: &[f64]) -> Option<State> {
        let p = self.xty.len();
        let mut matrix = self.gram.clone();
        for (column, penalty) in diagonal.iter().enumerate().take(p) {
            matrix[column * p + column] += penalty;
        }
        let factor = cholesky(&matrix, p)?;
        let mut beta = self.xty.clone();
        factor.solve(&mut beta);
        let inverse = factor.inverse();
        let rows = &self.design.rows;
        let fitted = rows.iter().map(|row| row.iter().map(|j| beta[*j]).sum());
        let leverage = rows.iter().map(|row| {
            row.iter()
                .map(|j| row.iter().map(|k| inverse[j * p + k]).sum::<f64>())
                .sum()
        });
        Some(State {
            fitted: fitted.collect(),
            leverage: leverage.collect(),
            log_det: factor.log_det(),
            inverse,
            beta,
        })
    }

    /// Ce que vaut `state`.
    pub(crate) fn score(&self, state: &State) -> Score {
        let parts = self.parts(&state.fitted, &state.leverage);
        Score {
            explained: dot(&self.xty, &state.beta),
            log_det: state.log_det,
            ..parts
        }
    }

    /// Ce que vaudrait `state` si les colonnes de `step` voyaient leur
    /// pénalité monter de chaque montant de `amounts` (tous ≥ 0) ; rien
    /// pour un montant qui ne se calcule pas.
    pub(crate) fn scan(&self, state: &State, step: &Step, amounts: &[f64]) -> Vec<Option<Score>> {
        let p = self.xty.len();
        let k = step.columns.len();
        let rows: Vec<&[f64]> = (step.columns.iter())
            .map(|c| &state.inverse[c * p..(c + 1) * p])
            .collect();
        let mut block = vec![0.0; k * k];
        for (a, row) in rows.iter().enumerate() {
            for (b, column) in step.columns.iter().enumerate() {
                block[a * k + b] = row[*column];
            }
        }
        let picked: Vec<f64> = step.columns.iter().map(|c| state.beta[*c]).collect();
        let mut reach = vec![vec![0.0; k]; self.design.rows.len()];
        for (post, columns) in self.design.rows.iter().enumerate() {
            for (a, row) in rows.iter().enumerate() {
                let mut sum = 0.0;
                for j in columns {
                    sum += row[*j];
                }
                reach[post][a] = sum;
            }
        }
        let base = self.score(state);
        let woodbury = Woodbury {
            state,
            step,
            block: &block,
            picked: &picked,
            reach: &reach,
        };
        amounts
            .iter()
            .map(|amount| {
                if *amount <= 0.0 {
                    Some(base.clone())
                } else {
                    self.shifted(&woodbury, *amount, &base)
                }
            })
            .collect()
    }

    /// Un montant de [`Problem::scan`].
    fn shifted(&self, w: &Woodbury<'_>, amount: f64, base: &Score) -> Option<Score> {
        let k = w.step.columns.len();
        let added: Vec<f64> = w
            .step
            .weights
            .iter()
            .map(|weight| amount * weight)
            .collect();
        let mut middle = w.block.to_vec();
        for (a, d) in added.iter().enumerate() {
            middle[a * k + a] += 1.0 / d;
        }
        let factor = cholesky(&middle, k)?;
        let mut v = w.picked.to_vec();
        factor.solve(&mut v);
        let mut fitted = w.state.fitted.clone();
        let mut leverage = w.state.leverage.clone();
        let mut solved = vec![0.0; k];
        for (i, u) in w.reach.iter().enumerate() {
            fitted[i] -= dot(u, &v);
            if w.step.leverage {
                solved.copy_from_slice(u);
                leverage[i] -= factor.spread(&mut solved);
            }
        }
        let parts = self.parts(&fitted, &leverage);
        let shift: f64 = added.iter().map(|d| d.ln()).sum::<f64>() + factor.log_det();
        Some(Score {
            explained: base.explained - dot(w.picked, &v),
            log_det: base.log_det + shift,
            ..parts
        })
    }

    /// PRESS, résidus et degrés de liberté de valeurs ajustées.
    fn parts(&self, fitted: &[f64], leverage: &[f64]) -> Score {
        let mut rss = 0.0;
        let mut squares = Vec::with_capacity(fitted.len());
        for ((y, f), h) in self.design.y.iter().zip(fitted).zip(leverage) {
            let residual = y - f;
            rss += residual * residual;
            // Un post qui fixe seul sa colonne (h = 1) n'a pas de résidu
            // hors ajustement : l'essai qui le permet ne vaut rien.
            let out = 1.0 - h;
            squares.push(if out > 1e-9 {
                (residual / out).powi(2)
            } else {
                f64::INFINITY
            });
        }
        Score {
            press: squares.iter().sum(),
            squares,
            rss,
            freedom: leverage.iter().sum(),
            explained: 0.0,
            log_det: 0.0,
        }
    }
}

/// Ce qu'un balayage de Woodbury garde d'un montant à l'autre : le bloc
/// `Eᵀ S E`, `Eᵀ β`, et pour chaque post `Eᵀ S xᵢ`.
struct Woodbury<'a> {
    state: &'a State,
    step: &'a Step,
    block: &'a [f64],
    picked: &'a [f64],
    reach: &'a [Vec<f64>],
}
