//! Chaque carte de l'inspecteur tient dans sa largeur (SV-503) : la
//! Réplique, le Titre, le Clip et la Transition s'arrêtent avant le bord
//! droit du panneau, avec sa marge, au lieu de le toucher. Depuis SV-486,
//! l'aide de la ligne « Hauteur » d'une réplique faisait sa carte plus
//! large que le panneau de 400 pt : coupée à droite par SV-500, elle n'y
//! avait plus ni marge ni bordure.
//!
//! Les projets et les gestes sont ceux de `heading.rs`, la police du poste
//! posée : sans elle, egui ne mesure aucun glyphe.

use egui::Id;
use egui::panel::PanelState;
use egui_kittest::kittest::{NodeT, Queryable, by};

use super::heading::{NARROWEST, WIDEST, cue, resize, title_layer, transition, video_clip};
use super::{Shown, TestResult};
use crate::SystemFont;

/// La marge intérieure d'un panneau de côté (`style::side`), en points.
const SIDE: f32 = 12.0;
/// La marge intérieure d'une carte (`inspector/fold.rs`), en points.
const CARD: f32 = 10.0;

/// LE CRITÈRE, le panneau posé à sa largeur minimale puis maximale : rien
/// de ce que montrent les cartes, de la tête de `first_card` vers le bas,
/// ne passe le bord droit de leur contenu, la marge de la carte et celle
/// du panneau laissées.
fn cards_fit(mut shown: Shown, first_card: &str) -> TestResult {
    crate::apply(&shown.harness.ctx, SystemFont::detect()?);
    for width in [NARROWEST, WIDEST] {
        resize(&mut shown, width);
        let panel = PanelState::load(&shown.harness.ctx, Id::new("inspecteur"));
        let panel = panel.ok_or("pas de panneau de l'inspecteur")?.outer_rect;
        let first = shown.harness.get_by_label(first_card).rect().top();
        let edge = panel.right() - SIDE - CARD;
        // La racine et les nœuds sans place n'ont pas de rectangle.
        let placed = by().predicate(|node| node.bounding_box().is_some());
        for node in shown.harness.query_all(placed) {
            let rect = node.rect();
            let carded = rect.left() >= panel.left() && rect.top() >= first;
            assert!(
                !carded || rect.right() <= edge + 0.5,
                "{width} : {:?} {rect:?} passe {edge}",
                node.accesskit_node().label()
            );
        }
    }
    Ok(())
}

/// La mutation qu'elle tue, dans `inspector/lift.rs` : l'aide de la ligne
/// « Hauteur » sur une seule ligne, plus large que le panneau.
#[test]
fn the_cue_card_fits_the_inspector() -> TestResult {
    cards_fit(cue()?, "Réplique")
}

#[test]
fn the_title_cards_fit_the_inspector() -> TestResult {
    cards_fit(title_layer()?, "Style du texte")
}

#[test]
fn the_clip_cards_fit_the_inspector() -> TestResult {
    cards_fit(video_clip()?, "Clip")
}

#[test]
fn the_transition_card_fits_the_inspector() -> TestResult {
    cards_fit(transition()?, "Transition")
}
