//! Les lignes de la LUT de la carte « Effets » (SV-446) : le chemin tapé
//! d'un fichier `.cube`, validé d'Entrée, et « Retirer la LUT ».
//!
//! **Le chemin se tient dans la mémoire d'egui**, d'une image à l'autre,
//! sous l'identifiant du clip : la carte le lit au geste qui le valide,
//! puis le vide.

use egui::{Button, Id, Key, TextEdit, Ui};

use super::super::column;
use super::super::dial::Held;
use super::{Slot, Strengths};
use crate::domain::ItemId;

/// Le libellé du champ du chemin.
const LUT_FIELD: &str = "LUT (.cube)";

/// L'identifiant du champ du chemin de la LUT du clip `clip`.
fn path_id(clip: &ItemId) -> Id {
    Id::new(("effets-lut", clip))
}

/// Retient `path`, la LUT que porte le clip `clip`, pour que son champ la
/// montre : la valeur de la carte ne porte que des forces.
pub(super) fn remember(ui: &Ui, clip: &ItemId, path: Option<&str>) {
    let id = path_id(clip).with("posée");
    let path = path.map(str::to_owned);
    ui.ctx().data_mut(|data| data.insert_temp(id, path));
}

/// Le chemin tapé dans le champ de la LUT de `clip`, vidé une fois lu.
pub(super) fn typed_path(ui: &Ui, clip: &ItemId) -> Option<String> {
    let id = path_id(clip);
    let typed: Option<String> = ui.ctx().data_mut(|data| data.remove_temp(id));
    typed
        .map(|text| text.trim().to_owned())
        .filter(|text| !text.is_empty())
}

/// Les lignes de la LUT : le champ d'un chemin à valider, et « Retirer la
/// LUT » ; les forces qu'un geste y demande.
pub(super) fn lut_row(ui: &mut Ui, held: &Held<'_, Strengths>) -> Option<Strengths> {
    let id = path_id(held.clip);
    let named = column::label(ui, LUT_FIELD);
    let mut text: String = ui
        .ctx()
        .data_mut(|data| data.get_temp(id))
        .unwrap_or_default();
    let placed: Option<String> = ui.ctx().data_mut(|data| data.get_temp(id.with("posée")))?;
    let edit = TextEdit::singleline(&mut text)
        .id(id.with("champ"))
        .hint_text(
            placed
                .as_deref()
                .unwrap_or("Chemin d'un .cube, puis Entrée"),
        )
        .desired_width(ui.available_width());
    let response = ui.add_enabled(held.open, edit).labelled_by(named.id);
    ui.ctx().data_mut(|data| data.insert_temp(id, text.clone()));
    let validated = response.lost_focus() && ui.input(|input| input.key_pressed(Key::Enter));
    ui.end_row();
    let kept = held.value.lut == Slot::Kept;
    ui.label("");
    let removed = ui
        .add_enabled(held.open && kept, Button::new("Retirer la LUT"))
        .on_hover_text("La LUT ôtée de l'image du clip")
        .clicked();
    ui.end_row();
    if validated && !text.trim().is_empty() {
        return Some(Strengths {
            lut: Slot::Typed,
            ..held.value
        });
    }
    removed.then_some(Strengths {
        lut: Slot::Absent,
        ..held.value
    })
}
