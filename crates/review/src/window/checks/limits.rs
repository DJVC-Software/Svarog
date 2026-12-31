//! Les seuils du contrôle du mix (SV-450), réglés sous les alertes : le
//! blanc le plus long du dialogue, la sonie visée et sa tolérance, le
//! plafond de la crête vraie, la baisse de la musique sous la voix,
//! l'écart d'un bruitage à son marqueur et la portée de ce marqueur.
//!
//! **Chaque seuil se glisse** et se tape après un double-clic, comme tout
//! réglage numérique (guide de design, § 9) ; sa valeur s'écrit en
//! `ACCENT` quand elle quitte celle d'ouverture, en `MUTED` sinon.
//! « Réinitialiser » les rend toutes : le double-clic, lui, ouvre la
//! saisie, que `DragValue` tient. Rien ne part au serveur avant
//! « Contrôler » : les seuils voyagent avec la demande.

use egui::{Button, DragValue, Grid, RichText, Ui};
use svarog_timeline::{MixThresholds, Timecode};

use super::super::style::MUTED;
use crate::look::ACCENT;

/// Le titre de la section.
pub(super) const LIMITS: &str = "Seuils";

/// Les seuils, dans les unités que le panneau montre.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(in crate::window) struct Limits {
    /// Le blanc le plus long, en millisecondes.
    gap_ms: i64,
    /// La sonie visée, en LUFS.
    target: i32,
    /// La tolérance, en LU.
    tolerance: i32,
    /// Le plafond de la crête vraie, en dBTP.
    ceiling: i32,
    /// La baisse de la musique, en dB.
    drop: i32,
    /// L'écart d'un bruitage, en millisecondes.
    offset_ms: i64,
    /// La portée d'un marqueur, en millisecondes.
    reach_ms: i64,
}

impl Default for Limits {
    fn default() -> Self {
        let base = MixThresholds::default();
        Self {
            gap_ms: millis(base.gap),
            target: base.loudness_target / 10,
            tolerance: base.loudness_tolerance / 10,
            ceiling: base.true_peak_ceiling / 10,
            drop: base.music_drop,
            offset_ms: millis(base.effect_offset),
            reach_ms: millis(base.effect_reach),
        }
    }
}

impl Limits {
    /// Les seuils que la demande porte.
    pub(in crate::window) fn thresholds(&self) -> MixThresholds {
        let time = |ms: i64| Timecode::new(ms, 1_000).unwrap_or(Timecode::ZERO);
        MixThresholds {
            gap: time(self.gap_ms),
            loudness_target: self.target * 10,
            loudness_tolerance: self.tolerance * 10,
            true_peak_ceiling: self.ceiling * 10,
            music_drop: self.drop,
            effect_offset: time(self.offset_ms),
            effect_reach: time(self.reach_ms),
        }
    }
}

/// La section des seuils ; ils changent sur place.
pub(super) fn show(ui: &mut Ui, limits: &mut Limits) {
    ui.label(RichText::new(LIMITS).size(13.0).strong());
    let neutral = Limits::default();
    Grid::new("seuils-du-controle")
        .num_columns(2)
        .spacing([12.0, 6.0])
        .show(ui, |ui| {
            let (gap, offset, reach) = (neutral.gap_ms, neutral.offset_ms, neutral.reach_ms);
            let rows: [(&str, &mut i64, i64); 3] = [
                ("Blanc max", &mut limits.gap_ms, gap),
                ("Écart bruitage", &mut limits.offset_ms, offset),
                ("Portée marqueur", &mut limits.reach_ms, reach),
            ];
            for (label, value, neutral) in rows {
                dial(ui, label, (value, neutral), (" ms", 0..=5_000));
            }
            let levels: [(&str, &mut i32, i32, &str); 4] = [
                ("Sonie visée", &mut limits.target, neutral.target, " LUFS"),
                ("Tolérance", &mut limits.tolerance, neutral.tolerance, " LU"),
                ("Crête max", &mut limits.ceiling, neutral.ceiling, " dBTP"),
                ("Baisse musique", &mut limits.drop, neutral.drop, " dB"),
            ];
            for (label, value, neutral, unit) in levels {
                dial(ui, label, (value, neutral), (unit, -60..=60));
            }
        });
    let changed = *limits != Limits::default();
    if ui
        .add_enabled(changed, Button::new("Réinitialiser"))
        .clicked()
    {
        *limits = Limits::default();
    }
}

/// Une ligne : son libellé, et le réglage de `value`, en `ACCENT` s'il
/// quitte `neutral`.
fn dial<T>(
    ui: &mut Ui,
    label: &str,
    (value, neutral): (&mut T, T),
    (unit, range): (&str, std::ops::RangeInclusive<T>),
) where
    T: egui::emath::Numeric + PartialEq,
{
    let color = if *value == neutral { MUTED } else { ACCENT };
    ui.label(RichText::new(label).color(MUTED));
    ui.scope(|ui| {
        ui.visuals_mut().override_text_color = Some(color);
        // Le signe moins typographique, à l'écran comme à la saisie.
        let dial = DragValue::new(value)
            .range(range)
            .suffix(unit)
            .custom_formatter(|value, _| format!("{value}").replace('-', "\u{2212}"))
            .custom_parser(|text| text.trim().replace('\u{2212}', "-").parse().ok());
        ui.add(dial);
    });
    ui.end_row();
}

/// `time` en millisecondes, tronqué.
fn millis(time: Timecode) -> i64 {
    let millis = i128::from(time.num()) * 1_000 / i128::from(time.den().get());
    i64::try_from(millis).unwrap_or(i64::MAX)
}
