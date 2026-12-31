//! La carte Master du panneau d'export (SV-475) : la cible de sonie et le
//! plafond de crête du projet, tapés, et `Appliquer`, qui les écrit en un
//! seul `audio_edit` `master_set` ; pour un préréglage de réseau, le
//! bouton qui pose ce que le réseau attend, −14 LUFS et −1 dBTP.
//!
//! **Les champs suivent le projet** : un master posé par l'agent, ou
//! défait, se relit dans les champs à la relecture, sauf pendant que le
//! propriétaire tape. Un champ vide n'a pas de cible ; les deux vides, le
//! master se retire.
//!
//! Une valeur qui ne se lit pas se dit sous la carte, sans appel ; une
//! valeur hors des bornes, le serveur la refuse et son refus se montre
//! comme ceux de toute écriture.

use egui::{Grid, RichText, TextEdit, Ui};
use svarog_timeline::Master;

use super::super::Ask;
use super::super::style::{MUTED, TOLD};
use crate::domain::{Edit, Op};

/// Le titre de la carte.
const TITLE: &str = "Master";
/// Le bouton qui écrit les champs.
const APPLY: &str = "Appliquer";
/// Le bouton du master des réseaux.
const NETWORK: &str = "Réseaux : −14 LUFS · −1 dBTP";
/// Ce que ce bouton dit au survol.
const NETWORK_HINT: &str = "La sonie et le plafond que TikTok, Reels et Shorts attendent : \
    l'export mesure le mix, pose le gain et limite les crêtes.";
/// Les préréglages des réseaux, qui proposent leur master.
const NETWORKS: [&str; 4] = ["tiktok", "reels", "shorts", "square_1080"];
/// Le master des réseaux, en dixièmes : −14 LUFS, −1 dBTP.
const NETWORK_MASTER: (i32, i32) = (-140, -10);

/// La carte : les champs tapés, le master qu'ils montrent, et ce qu'un
/// champ illisible laisse à dire.
#[derive(Debug, Default)]
pub(in crate::window) struct Mastering {
    lufs: String,
    true_peak: String,
    shown: Option<Master>,
    said: Option<String>,
}

impl Mastering {
    /// Les champs refaits sur `master`, celui du projet relu, s'il a
    /// changé depuis qu'ils le montrent.
    pub(in crate::window) fn read(&mut self, master: Master) {
        if self.shown == Some(master) {
            return;
        }
        self.shown = Some(master);
        self.lufs = master.lufs().map(decimal).unwrap_or_default();
        self.true_peak = master.true_peak().map(decimal).unwrap_or_default();
    }

    /// La carte, sous le préréglage `preset` ; et l'écriture qu'elle
    /// demande.
    pub(super) fn show(&mut self, ui: &mut Ui, preset: Option<&str>, free: bool) -> Option<Ask> {
        ui.separator();
        ui.label(RichText::new(TITLE).strong());
        Grid::new("master")
            .num_columns(3)
            .spacing([12.0, 8.0])
            .show(ui, |ui| {
                typed(ui, ("Sonie", "LUFS"), &mut self.lufs, free);
                typed(ui, ("Crête vraie", "dBTP"), &mut self.true_peak, free);
            });
        let network = preset.is_some_and(|preset| NETWORKS.contains(&preset));
        let asked = ui
            .horizontal(|ui| {
                let applied = ui.add_enabled(free, egui::Button::new(APPLY)).clicked();
                let proposed = network
                    && ui
                        .add_enabled(free, egui::Button::new(NETWORK))
                        .on_hover_text(NETWORK_HINT)
                        .clicked();
                (applied, proposed)
            })
            .inner;
        if let Some(said) = &self.said {
            ui.label(RichText::new(said).color(TOLD));
        }
        self.asked(asked)
    }

    /// L'écriture que le clic `(applied, proposed)` demande.
    fn asked(&mut self, (applied, proposed): (bool, bool)) -> Option<Ask> {
        let master = if proposed {
            let (lufs, peak) = NETWORK_MASTER;
            Master::new(Some(lufs), Some(peak)).ok()?
        } else if applied {
            match self.typed() {
                Ok(master) => master,
                Err(said) => {
                    self.said = Some(said);
                    return None;
                }
            }
        } else {
            return None;
        };
        self.said = None;
        // Les champs se relisent sur ce que le serveur aura écrit.
        self.shown = None;
        Some(Ask::Write(Edit {
            op: Op::Master(master),
            guard: Vec::new(),
        }))
    }

    /// Le master que les champs disent, ou ce qui empêche de le lire.
    fn typed(&self) -> Result<Master, String> {
        let lufs = tenths(&self.lufs, "sonie")?;
        let peak = tenths(&self.true_peak, "crête")?;
        Master::new(lufs, peak).map_err(|refused| refused.to_string())
    }
}

/// Une ligne de la carte : son libellé, son champ et son unité.
fn typed(ui: &mut Ui, (label, unit): (&str, &str), text: &mut String, free: bool) {
    let label = ui.label(RichText::new(label).color(MUTED));
    let field = TextEdit::singleline(text).desired_width(64.0);
    ui.add_enabled(free, field).labelled_by(label.id);
    ui.label(RichText::new(unit).color(MUTED));
    ui.end_row();
}

/// `tenths` dixièmes écrits en décimal, au signe moins typographique.
fn decimal(tenths: i32) -> String {
    format!("{:.1}", f64::from(tenths) / 10.0)
        .replace('-', "−")
        .replace('.', ",")
}

/// Le champ `text`, la `what` du master, en dixièmes : `None` vide ; ce
/// qui se dit sous la carte s'il ne se lit pas.
fn tenths(text: &str, what: &str) -> Result<Option<i32>, String> {
    let typed = text.trim();
    if typed.is_empty() {
        return Ok(None);
    }
    let unreadable = || format!("{what} illisible : {typed}");
    let value: f64 = typed
        .replace('−', "-")
        .replace(',', ".")
        .parse()
        .map_err(|_| unreadable())?;
    let scaled = (value * 10.0).round();
    // Hors de ±1 000 dB, la valeur n'a rien d'une sonie : illisible.
    if !scaled.is_finite() || scaled.abs() > 10_000.0 {
        return Err(unreadable());
    }
    #[expect(clippy::cast_possible_truncation, reason = "borné à ±10 000")]
    let scaled = scaled as i32;
    Ok(Some(scaled))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_field_reads_either_minus_and_either_decimal_mark_and_empty_is_no_target() {
        assert_eq!(tenths("−14,5", "sonie"), Ok(Some(-145)));
        assert_eq!(tenths("-1", "crête"), Ok(Some(-10)));
        assert_eq!(tenths("  ", "sonie"), Ok(None));
        assert_eq!(
            tenths("fort", "sonie"),
            Err("sonie illisible : fort".to_owned())
        );
    }

    #[test]
    fn the_network_button_writes_minus_fourteen_and_minus_one()
    -> Result<(), svarog_timeline::MasterError> {
        let mut card = Mastering::default();
        let network = Op::Master(Master::new(Some(-140), Some(-10))?);
        let asked = card.asked((false, true));
        assert!(matches!(asked, Some(Ask::Write(edit)) if edit.op == network));
        Ok(())
    }

    #[test]
    fn the_fields_follow_the_project_master() -> Result<(), svarog_timeline::MasterError> {
        let mut card = Mastering::default();
        card.read(Master::new(Some(-160), None)?);
        assert_eq!((card.lufs.as_str(), card.true_peak.as_str()), ("−16,0", ""));
        Ok(())
    }
}
