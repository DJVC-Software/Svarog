//! L'histoire d'un post lue comme une trajectoire (SV-459) : ses vues à
//! n'importe quel âge couvert par ses relevés, interpolées **en log**
//! (`ln V` linéaire en `ln t`, comme `age.rs`), et sa pente récente.
//!
//! **Rien hors des relevés** : un âge avant le premier relevé ou après le
//! dernier n'a pas de vues, sauf l'âge zéro, où un post n'en a aucune. Un
//! post de référence n'entre dans une prévision qu'aux âges qu'il a
//! vraiment traversés sous la relève.

use super::super::age::{Reading, WEEK};

/// La pente se lit depuis la moitié de l'âge ; un relevé plus proche que
/// ce rapport de l'âge visé ne la dit pas.
const SPAN: f64 = 1.25;

/// Les relevés d'un post, en âges.
#[derive(Clone, Debug, Default)]
pub(super) struct Path {
    /// `(âge, ln âge, ln vues)`, dans l'ordre des âges ; vues positives.
    points: Vec<(i64, f64, f64)>,
    /// L'instant où ses vues à J+7 se sont sues : celui de son premier
    /// relevé à J+7 ou après, s'il en a un avant aussi.
    pub known: Option<i64>,
}

impl Path {
    /// La trajectoire d'un post publié à `published`, relevé par
    /// `readings`.
    pub(super) fn new(published: i64, readings: &[Reading]) -> Self {
        let mut points: Vec<(i64, f64, f64)> = readings
            .iter()
            .filter(|reading| reading.at > published && reading.views > 0.0)
            .map(|reading| {
                let age = reading.at - published;
                (age, log_age(age), reading.views.ln())
            })
            .collect();
        points.sort_by_key(|point| point.0);
        let before = points.first().is_some_and(|first| first.0 <= WEEK);
        let known = points
            .iter()
            .find(|point| point.0 >= WEEK)
            .filter(|_| before)
            .map(|point| published + point.0);
        Self { points, known }
    }

    /// `ln V` à `age`, entre le premier et le dernier relevé.
    pub(super) fn level(&self, age: i64) -> Option<f64> {
        let at = log_age(age);
        let after = self.points.partition_point(|point| point.0 < age);
        let high = self.points.get(after)?;
        if high.0 == age {
            return Some(high.2);
        }
        let low = self.points.get(after.checked_sub(1)?)?;
        Some(low.2 + (high.2 - low.2) * (at - low.1) / (high.1 - low.1))
    }

    /// Les vues à `age` : aucune à la publication.
    pub(super) fn views(&self, age: i64) -> Option<f64> {
        if age <= 0 {
            return Some(0.0);
        }
        self.level(age).map(f64::exp)
    }

    /// La pente en log de ses vues jusqu'à `age`, depuis la moitié de cet
    /// âge, ou son premier relevé s'il est plus tard (Pinto et al., 2013) ;
    /// rien si un seul relevé la couvre.
    pub(super) fn slope(&self, age: i64) -> Option<f64> {
        let first = self.points.first()?;
        let from = (age / 2).max(first.0);
        let (low, high) = (log_age(from), log_age(age));
        if high - low < SPAN.ln() {
            return None;
        }
        Some((self.level(age)? - self.level(from)?) / (high - low))
    }

    /// L'âge de son dernier relevé, et le nombre de ses relevés.
    pub(super) fn reach(&self) -> (i64, usize) {
        (
            self.points.last().map_or(0, |point| point.0),
            self.points.len(),
        )
    }
}

#[expect(
    clippy::cast_precision_loss,
    reason = "un âge en secondes tient dans un f64"
)]
pub(super) fn log_age(seconds: i64) -> f64 {
    (seconds.max(1) as f64).ln()
}
