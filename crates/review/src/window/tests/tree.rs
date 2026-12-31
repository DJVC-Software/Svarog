//! Ce que l'arbre d'accessibilité de la fenêtre nomme, tel que les
//! épreuves le comparent.

use egui::accesskit::Role;
use egui_kittest::Harness;
use egui_kittest::kittest::{AccessKitNode, NodeT, Queryable};

use super::{Shown, Window};

/// Les titres de la barre des menus.
const MENUS: [&str; 5] = ["Fichier", "Édition", "Montage", "Affichage", "Aide"];

/// Tout ce que l'arbre nomme, libellé ou valeur, dans l'ordre.
///
/// Sans les `TextRun` : egui en pend un sous chaque libellé, qui en répète
/// le texte glyphe par glyphe — vide ici, faute de police. Sans les titres
/// des menus (SV-418), les mêmes sur chaque écran : `menus.rs` a ses
/// propres épreuves.
pub(super) fn said(shown: &Shown) -> Vec<String> {
    named(&shown.harness)
}

/// `before`, ce que l'arbre nommait avant un appel, avec `told` dit dans la
/// barre juste avant ses boutons, que « Exporter » ouvre sur une scène
/// montrée et « Relire » sinon (SV-410) : ce qu'un appel qui n'aboutit pas laisse à
/// dire, et rien d'autre de changé (SV-349, `bar.rs`).
pub(super) fn telling(before: &[String], told: &[&str]) -> Vec<String> {
    let at = before
        .iter()
        .position(|label| label == "Exporter" || label == "Relire")
        .unwrap_or(before.len());
    let (head, tail) = before.split_at(at);
    let told = told.iter().map(|label| (*label).to_owned());
    head.iter()
        .cloned()
        .chain(told)
        .chain(tail.iter().cloned())
        .collect()
}

/// Ce que [`said`] lit, dans le harnais de la fenêtre.
pub(super) fn named(harness: &Harness<'static, Option<Window>>) -> Vec<String> {
    let named = |node: &AccessKitNode<'_>| {
        let menu = node.role() == Role::Button
            && node
                .label()
                .is_some_and(|label| MENUS.contains(&label.as_str()));
        node.role() != Role::TextRun && !menu && (node.label().is_some() || node.value().is_some())
    };
    harness
        .query_all_by(named)
        .filter_map(|node| node.accesskit_node().label().or_else(|| node.value()))
        .collect()
}
