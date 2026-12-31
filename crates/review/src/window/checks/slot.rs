//! Le créneau prévu dans « Avant de publier » (SV-480) : le jour et la
//! tranche de trois heures où l'auteur compte publier. La prévision s'en
//! sert, et le levier du créneau se compare à lui ; sans créneau prévu,
//! elle prend la moyenne de ses posts.

use egui::{ComboBox, Ui};

use crate::domain::Slot;
use crate::insight::engine::clock::{BANDS, DAYS};

/// Le libellé du jour.
pub(in crate::window) const DAY: &str = "jour";
/// Le libellé de la tranche.
const HOURS: &str = "heures";
/// Ce que montre le jour tant qu'aucun créneau n'est prévu.
const UNSET: &str = "pas prévu";
/// La largeur de chaque liste : « mercredi » et « 21–24 h » y tiennent,
/// et les deux tiennent dans le panneau.
const WIDTH: f32 = 72.0;
/// Ce que le survol explique.
const HINT: &str = "Quand tu comptes publier, à l'heure de Paris : la prévision s'en sert";

/// Les deux listes du créneau prévu `slot`.
pub(super) fn show(ui: &mut Ui, slot: &mut Option<Slot>) {
    ui.horizontal(|ui| {
        let day = slot.map_or(UNSET, |slot| DAYS.get(slot.day).copied().unwrap_or(UNSET));
        ComboBox::new("jour-prevu", DAY)
            .width(WIDTH)
            .selected_text(day)
            .show_ui(ui, |ui| {
                if ui.selectable_label(slot.is_none(), UNSET).clicked() {
                    *slot = None;
                }
                for (rank, name) in DAYS.iter().enumerate() {
                    let chosen = slot.is_some_and(|slot| slot.day == rank);
                    if ui.selectable_label(chosen, *name).clicked() {
                        let hour = slot.map_or(18, |slot| slot.hour);
                        *slot = Some(Slot { day: rank, hour });
                    }
                }
            })
            .response
            .on_hover_text(HINT);
        let Some(held) = slot.as_mut() else {
            return;
        };
        ComboBox::new("tranche-prevue", HOURS)
            .width(WIDTH)
            .selected_text(band(held.hour))
            .show_ui(ui, |ui| {
                for (rank, name) in BANDS.iter().enumerate() {
                    let start = u8::try_from(rank * 3).unwrap_or_default();
                    if ui
                        .selectable_label(held.hour / 3 == start / 3, *name)
                        .clicked()
                    {
                        held.hour = start;
                    }
                }
            });
    });
}

/// La tranche de l'heure `hour` : « 18–21 h ».
fn band(hour: u8) -> &'static str {
    BANDS
        .get(usize::from(hour / 3))
        .copied()
        .unwrap_or_default()
}
