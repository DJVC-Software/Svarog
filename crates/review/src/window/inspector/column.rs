//! La colonne des libellés de l'inspecteur (SV-466, défaut 10) : une seule
//! largeur pour toutes ses cartes, pour que les valeurs, les curseurs et
//! les champs de Clip, Audio, Transformation, Style du texte ou Transition
//! commencent au même x.
//!
//! **La largeur se calcule, avec un plancher.** Chaque libellé de grille
//! se mesure dans la police du poste : la colonne prend le plus large vu,
//! jamais moins que [`FLOOR`]. Un libellé plus large l'élargit pour toutes
//! les cartes, et l'image se refait aussitôt (`request_discard`) : aucun
//! libellé n'est coupé, aucune carte ne s'aligne seule. La largeur se garde
//! dans la mémoire d'egui le temps de la fenêtre, sans rétrécir : passer
//! d'un clip à un titre ne fait pas sauter les valeurs.

use std::fmt::Debug;
use std::hash::Hash;

use egui::{Align, Context, Grid, Id, Layout, Response, RichText, Ui, vec2};

use super::super::style::MUTED;

/// La largeur de la colonne au moins, en points : la largeur commune
/// d'avant SV-466, que les libellés courants ne passent pas.
const FLOOR: f32 = 118.0;
/// L'écart entre deux colonnes, puis entre deux lignes, en points.
const SPACING: [f32; 2] = [12.0, 6.0];

/// La largeur de la colonne des libellés à cette image.
fn width(ctx: &Context) -> f32 {
    let seen: Option<f32> = ctx.data(|data| data.get_temp(key()));
    seen.map_or(FLOOR, |seen| seen.max(FLOOR))
}

/// Une grille de `columns` colonnes, la première de la largeur commune ;
/// ce que `rows` rend.
///
/// **Le plancher d'egui vaut pour toutes les colonnes.** Il garde sa place
/// à la valeur d'une grille de deux dès la première image, où egui ne
/// donne à la dernière colonne que ce plancher. Mais il poussait la
/// colonne étroite des images clés, troisième, à 118 points, et
/// l'inspecteur hors de sa largeur maximale (SV-492) : à trois colonnes,
/// [`label`] tient seul celui des libellés.
pub(super) fn grid<R>(
    ui: &mut Ui,
    id: impl Hash + Debug,
    columns: usize,
    rows: impl FnOnce(&mut Ui) -> R,
) -> R {
    Grid::new(id)
        .num_columns(columns)
        .min_col_width(if columns > 2 { 0.0 } else { FLOOR })
        .spacing(SPACING)
        .show(ui, rows)
        .inner
}

/// Le libellé `text` en retrait, dans une cellule de la largeur commune ;
/// un libellé plus large élargit la colonne pour tout l'inspecteur.
pub(super) fn label(ui: &mut Ui, text: &str) -> Response {
    let width = width(ui.ctx());
    let size = vec2(width, ui.spacing().interact_size.y);
    let layout = Layout::left_to_right(Align::Center);
    let named = ui
        .allocate_ui_with_layout(size, layout, |ui| {
            ui.set_min_width(width);
            ui.label(RichText::new(text).color(MUTED))
        })
        .inner;
    let needed = named.rect.width().ceil();
    if needed > width {
        ui.ctx().data_mut(|data| data.insert_temp(key(), needed));
        ui.ctx().request_discard("colonne des libellés élargie");
    }
    named
}

/// Une ligne qui ne fait que montrer : le libellé, puis la valeur.
pub(super) fn field(ui: &mut Ui, text: &str, value: &str) {
    label(ui, text);
    ui.label(value);
    ui.end_row();
}

/// Où la mémoire d'egui garde la largeur.
fn key() -> Id {
    Id::new("inspecteur-colonne-des-libellés")
}

#[cfg(test)]
mod tests {
    use egui_kittest::Harness;
    use egui_kittest::kittest::Queryable;

    use super::*;

    /// Deux cartes, chacune son libellé, puis un bouton pour valeur.
    fn cards(first: &'static str, second: &'static str) -> Harness<'static> {
        let mut harness = Harness::new_ui(move |ui| {
            for (name, text) in [("une", first), ("deux", second)] {
                grid(ui, name, 2, |ui| {
                    label(ui, text);
                    let _ = ui.button(format!("valeur {name}"));
                    ui.end_row();
                });
            }
        });
        harness.run();
        harness
    }

    #[test]
    fn two_grids_start_their_values_at_the_same_x() {
        let harness = cards("Piste", "Recadrage gauche");
        let left = |label| harness.get_by_label(label).rect().left();
        let gap = (left("valeur une") - left("valeur deux")).abs();
        assert!(gap < 0.5, "{gap} points d'écart");
    }

    #[test]
    fn a_label_wider_than_the_floor_widens_every_grid_without_being_cut() {
        let long = "Un libellé bien plus long que la colonne";
        let harness = cards("Piste", long);
        let shown = harness.get_by_label(long).rect();
        let left = |label| harness.get_by_label(label).rect().left();
        assert!(left("valeur une") >= shown.right(), "{shown:?}");
        let gap = (left("valeur une") - left("valeur deux")).abs();
        assert!(gap < 0.5, "{gap} points d'écart");
    }
}
