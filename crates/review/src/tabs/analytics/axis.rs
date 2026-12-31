//! Les axes de la courbe (SV-425) : une échelle aux graduations rondes,
//! la place de chaque jour et de chaque valeur dans le cadre, et leur
//! tracé discret, en retrait des courbes.

use egui::{Align2, FontId, Painter, Rect, Stroke, pos2};

use super::words;
use crate::buffer::{Day, Measure};
use crate::window::style;

/// Le nombre de graduations visé sur l'axe des valeurs.
const TICKS: f64 = 5.0;
/// Le nombre de dates visé sur l'axe des jours.
const DATES: usize = 8;

/// L'échelle des valeurs : de zéro à `top`, gradué tous les `step`.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Scale {
    pub top: f64,
    pub step: f64,
}

/// L'échelle ronde qui contient `max` : un pas de 1, 2, 2,5 ou 5 fois une
/// puissance de dix, et un sommet sur une graduation. Une série nulle
/// garde une échelle de zéro à cinq, pour que l'axe reste lisible.
pub(crate) fn scale(max: f64) -> Scale {
    if max <= 0.0 || !max.is_finite() {
        return Scale {
            top: TICKS,
            step: 1.0,
        };
    }
    let raw = max / TICKS;
    let power = 10f64.powf(raw.log10().floor());
    let step = [1.0, 2.0, 2.5, 5.0, 10.0]
        .iter()
        .map(|factor| factor * power)
        .find(|step| *step >= raw)
        .unwrap_or(10.0 * power);
    Scale {
        top: (max / step).ceil() * step,
        step,
    }
}

/// L'abscisse du jour `index` sur `count`, dans `plot`.
pub(crate) fn x(plot: Rect, index: usize, count: usize) -> f32 {
    if count < 2 {
        return plot.center().x;
    }
    #[allow(clippy::cast_precision_loss)] // une période tient en 90 jours
    let share = index as f32 / (count - 1) as f32;
    plot.left() + share * plot.width()
}

/// L'ordonnée de `value` sur `scale`, dans `plot`.
pub(crate) fn y(plot: Rect, scale: Scale, value: f64) -> f32 {
    #[allow(clippy::cast_possible_truncation)] // un rapport entre 0 et 1
    let share = (value / scale.top).clamp(0.0, 1.0) as f32;
    plot.bottom() - share * plot.height()
}

/// Les lignes de graduation et leurs valeurs, à gauche de `plot`.
pub(super) fn values(painter: &Painter, plot: Rect, scale: Scale, measure: Measure) {
    let font = FontId::proportional(style::DETAIL);
    let mut value = 0.0;
    while value <= scale.top + scale.step / 2.0 {
        let at = y(plot, scale, value);
        let stroke = Stroke::new(1.0, style::EDGE);
        painter.hline(plot.left()..=plot.right(), at, stroke);
        let anchor = pos2(plot.left() - 8.0, at);
        let text = words::tick(measure, value);
        painter.text(
            anchor,
            Align2::RIGHT_CENTER,
            text,
            font.clone(),
            style::MUTED,
        );
        value += scale.step;
    }
}

/// Les dates sous `plot`, une sur quelques-unes, la dernière toujours.
pub(super) fn dates(painter: &Painter, plot: Rect, days: &[Day]) {
    let font = FontId::proportional(style::DETAIL);
    let every = days.len().div_ceil(DATES).max(1);
    for (index, day) in days.iter().enumerate().rev().step_by(every) {
        let at = pos2(x(plot, index, days.len()), plot.bottom() + 8.0);
        // Les dates du bord s'alignent sur lui, pour ne pas déborder.
        let align = if index + 1 == days.len() && days.len() > 1 {
            Align2::RIGHT_TOP
        } else if index == 0 && days.len() > 1 {
            Align2::LEFT_TOP
        } else {
            Align2::CENTER_TOP
        };
        painter.text(at, align, words::short(day), font.clone(), style::MUTED);
    }
}

#[cfg(test)]
mod tests {
    use super::{Scale, scale};

    #[test]
    fn the_scale_rounds_up_to_a_round_step() {
        assert_eq!(
            scale(12_345.0),
            Scale {
                top: 12_500.0,
                step: 2_500.0
            }
        );
        assert_eq!(
            scale(9.0),
            Scale {
                top: 10.0,
                step: 2.0
            }
        );
        assert_eq!(
            scale(400.0),
            Scale {
                top: 400.0,
                step: 100.0
            }
        );
    }

    #[test]
    fn an_empty_series_keeps_a_readable_scale() {
        assert_eq!(
            scale(0.0),
            Scale {
                top: 5.0,
                step: 1.0
            }
        );
    }
}
