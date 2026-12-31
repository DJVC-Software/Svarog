//! Ce que la barre de transport dit à droite, discret : ce que l'image
//! montre (`composé` ou `lecture`) et où en est le rendu d'une lecture.
//!
//! **Jamais sur les boutons** (SV-492) : sur un moniteur étroit, un texte
//! s'abrège par « … » dans la place qui reste à droite du dernier bouton,
//! le texte entier au survol ; sans même [`ROOM`], il se tait, et ceux à sa
//! gauche aussi.

use std::sync::Arc;

use egui::text::{LayoutJob, TextWrapping};
use egui::{Align2, FontId, Galley, Rect, Ui, pos2};

use super::super::style::MUTED;
use super::super::timeline::labeled;

/// La place au-dessous de laquelle un texte se tait plutôt que de ne
/// montrer que « … », en points.
const ROOM: f32 = 32.0;
/// L'écart entre deux textes, puis entre un texte et le dernier bouton.
pub(super) const GAP: f32 = 12.0;

/// `said`, de droite à gauche depuis le bord droit de `strip`, sans
/// passer à gauche de `floor`.
pub(super) fn show(ui: &Ui, strip: Rect, said: &[String], floor: f32) {
    let mut right = strip.right() - 4.0;
    for text in said.iter().rev() {
        let Some(galley) = fitted(ui, text, right - floor) else {
            return;
        };
        let at = pos2(right, strip.center().y);
        let drawn = Align2::RIGHT_CENTER.anchor_size(at, galley.size());
        let elided = galley.elided;
        ui.painter().galley(drawn.min, galley, MUTED);
        let response = labeled(ui, ui.id().with(("moniteur", text)), drawn, text);
        if elided {
            response.on_hover_text(text);
        }
        right = drawn.left() - GAP;
    }
}

/// `text` sur une ligne d'au plus `room` points, abrégé s'il le faut ;
/// `None` s'il n'a pas la place de se dire.
fn fitted(ui: &Ui, text: &str, room: f32) -> Option<Arc<Galley>> {
    if room < ROOM {
        return None;
    }
    let font = FontId::proportional(11.5);
    let mut job = LayoutJob::simple_singleline(text.to_owned(), font, MUTED);
    job.wrap = TextWrapping::truncate_at_width(room);
    Some(ui.painter().layout_job(job))
}

#[cfg(test)]
mod tests {
    use egui::{Rect, pos2};
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::show;

    /// La barre de 0 à 400 points, ses boutons finissant en `floor`, et
    /// `said` à droite.
    fn shown(said: &'static [&'static str], floor: f32) -> Harness<'static> {
        let mut harness = Harness::new_ui(move |ui| {
            let strip = Rect::from_min_max(pos2(0.0, 0.0), pos2(400.0, 48.0));
            let said: Vec<String> = said.iter().map(|text| (*text).to_owned()).collect();
            show(ui, strip, &said, floor);
        });
        harness.run();
        harness
    }

    #[test]
    fn with_room_the_text_is_said_whole() {
        let harness = shown(&["composé"], 200.0);
        assert!(harness.query_by_label("composé").is_some());
    }

    #[test]
    fn on_a_narrow_monitor_no_text_passes_left_of_the_last_button() {
        let said = &["composé", "rendu de la lecture en cours, 45 %"];
        let harness = shown(said, 300.0);
        for text in said {
            if let Some(node) = harness.query_by_label(text) {
                assert!(node.rect().left() >= 300.0, "« {text} » {:?}", node.rect());
            }
        }
        let status = harness.query_by_label(said[1]);
        assert!(status.is_some(), "l'état se tait au lieu de s'abréger");
    }

    #[test]
    fn without_even_a_few_letters_of_room_the_text_is_silent() {
        let harness = shown(&["composé"], 390.0);
        assert!(harness.query_by_label("composé").is_none());
    }
}
