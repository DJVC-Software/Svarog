//! La marque d'un bloc imbriqué sur son pavé (SV-525) : deux feuillets
//! décalés au coin bas droit, comme Premiere marque une séquence
//! imbriquée, et un liseré de la même teinte. Tant que son pré-rendu
//! n'est pas prêt, le pavé se voile et le dit : l'aperçu et la lecture
//! l'attendent (ADR 0023). Ce qu'il dit est aussi un nœud de l'arbre
//! d'accessibilité, que les épreuves lisent.
//!
//! Des formes et pas un glyphe : la police de la fenêtre n'a pas tous les
//! symboles, et une boîte vide ne se lirait pas.

use egui::{Align2, Color32, Rect, Stroke, StrokeKind, Ui, pos2, vec2};

use super::preview::Strip;
use super::timeline::{font, labeled};
use crate::domain::Block;

/// Une teinte d'encre violette, distincte du rouge de la tête de lecture,
/// du corail des mouvements et du jaune de la sélection.
const MARK: Color32 = Color32::from_rgb(190, 150, 255);
/// Le côté d'un feuillet.
const LEAF: f32 = 7.0;

/// La marque de `block` sur son pavé `rect`, s'il est un bloc imbriqué.
pub(super) fn show(ui: &Ui, strip: &Strip<'_>, block: &Block, rect: Rect) {
    let Some(state) = state(strip, block) else {
        return;
    };
    let painter = ui.painter_at(rect.intersect(strip.canvas.area));
    painter.rect_stroke(rect.shrink(1.5), 2.0, (1.0, MARK), StrokeKind::Inside);
    // Au coin bas droit : le nom tient le coin haut gauche, l'état du
    // pré-rendu le coin haut droit.
    let corner = rect.right_bottom() - vec2(LEAF + 7.0, LEAF + 7.0);
    for (nth, fill) in [(1.0, Color32::from_black_alpha(160)), (0.0, MARK)] {
        let leaf = Rect::from_min_size(corner + vec2(nth, nth) * 3.0, vec2(LEAF, LEAF));
        painter.rect(leaf, 1.0, fill, Stroke::new(1.0, MARK), StrokeKind::Inside);
    }
    if state != "ready" {
        painter.rect_filled(rect, 0.0, Color32::from_black_alpha(110));
        let said = said(state);
        let written = painter.text(
            pos2(rect.right() - 4.0, rect.top() + 3.0),
            Align2::RIGHT_TOP,
            said,
            font(),
            MARK,
        );
        labeled(ui, ui.id().with(("pré-rendu", &block.id)), written, said);
    }
}

/// L'état du pré-rendu du média de `block`, s'il est un bloc imbriqué.
fn state<'s>(strip: &Strip<'s>, block: &Block) -> Option<&'s str> {
    let media = block.media.as_deref()?;
    let catalogue = &strip.look.scene.facts().media;
    let medium = catalogue.iter().find(|medium| medium.id == media)?;
    medium.nested.as_deref()
}

/// Ce que le pavé dit d'un pré-rendu qui n'est pas prêt.
fn said(state: &str) -> &'static str {
    match state {
        "failed" => "pré-rendu en échec",
        "waiting" => "pré-rendu en attente",
        _ => "pré-rendu…",
    }
}
