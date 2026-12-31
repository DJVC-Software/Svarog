//! Ce que les panneaux de l'écran partagent (SV-349), et les sections de
//! l'accueil (SV-355) : leur cadre, le titre d'une section, et la ligne
//! d'un champ, son libellé en retrait et sa valeur en clair. Libellés et
//! données seulement : aucun panneau ne porte de phrase.
//!
//! Chaque zone de l'écran a son fond, un ton au-dessus de la scène : la
//! barre en haut, les panneaux de côté, puis la timeline au centre, la
//! plus sombre, où l'image doit dominer.

use egui::{Button, Color32, Frame, Margin, RichText, Stroke, Ui};

/// Le fond de la barre du projet et des cartes.
pub(crate) const BAR: Color32 = Color32::from_gray(38);
/// Le fond des panneaux de côté.
pub(crate) const SIDE: Color32 = Color32::from_gray(30);
/// Le trait qui sépare une zone de sa voisine.
pub(crate) const EDGE: Color32 = Color32::from_gray(52);
/// Le fond d'un élément interactif au repos (`docs/design/README.md` § 6).
pub(crate) const IDLE: Color32 = Color32::from_gray(46);
/// Son trait au repos.
pub(crate) const IDLE_EDGE: Color32 = Color32::from_gray(58);
/// Son fond survolé.
pub(crate) const HOVER: Color32 = Color32::from_gray(60);
/// Son trait survolé.
pub(crate) const HOVER_EDGE: Color32 = Color32::from_gray(88);
/// Un texte en clair, sur un fond sombre.
pub(crate) const BRIGHT: Color32 = Color32::from_gray(236);
/// Le texte posé sur l'accent : celui d'un bouton principal.
pub(crate) const ON_ACCENT: Color32 = Color32::from_rgb(8, 38, 27);
/// La taille du titre d'une page (`docs/design/README.md` § 4).
pub(crate) const TITLE: f32 = 20.0;
/// La taille du titre d'une carte ou d'une section.
pub(crate) const HEADING: f32 = 13.0;
/// La taille d'un détail : chemin, date, unité.
pub(crate) const DETAIL: f32 = 11.0;
/// La teinte d'un libellé, en retrait de sa valeur.
pub(crate) const MUTED: Color32 = Color32::from_gray(140);
/// La teinte d'un constat du serveur ou de la fenêtre.
pub(crate) const TOLD: Color32 = Color32::from_rgb(240, 170, 90);
/// Un vumètre sous −12 dBFS : le son a de la marge (SV-413).
pub(crate) const METER_SAFE: Color32 = Color32::from_rgb(70, 190, 120);
/// Un vumètre de −12 à −1 dBFS : un son fort, encore propre.
pub(crate) const METER_HOT: Color32 = Color32::from_rgb(230, 196, 80);
/// Un vumètre au-dessus de −1 dBFS : la saturation guette.
pub(crate) const METER_CLIP: Color32 = Color32::from_rgb(230, 70, 60);
/// Le fond d'un vumètre, sous ses barres.
pub(crate) const METER_BED: Color32 = Color32::from_gray(12);

/// Le cadre de la barre du projet.
pub(super) fn bar() -> Frame {
    Frame::new()
        .fill(BAR)
        .inner_margin(Margin::symmetric(12, 8))
        .stroke(Stroke::new(1.0, EDGE))
}

/// Le cadre d'un panneau de côté.
pub(super) fn side() -> Frame {
    Frame::new()
        .fill(SIDE)
        .inner_margin(Margin::same(12))
        .stroke(Stroke::new(1.0, EDGE))
}

/// Le cadre d'une section de l'accueil (SV-355), du ton de la barre.
pub(crate) fn card() -> Frame {
    Frame::new()
        .fill(BAR)
        .inner_margin(Margin::same(16))
        .corner_radius(6)
        .stroke(Stroke::new(1.0, EDGE))
}

/// Le titre d'une section de panneau.
pub(crate) fn heading(ui: &mut Ui, title: &str) {
    ui.label(RichText::new(title).size(HEADING).strong());
    ui.add_space(6.0);
}

/// Une ligne de grille : `label` en retrait, `value` en clair.
pub(super) fn field(ui: &mut Ui, label: &str, value: &str) {
    ui.label(RichText::new(label).color(MUTED));
    ui.label(value);
    ui.end_row();
}

/// Le bouton de l'action qu'un écran attend (SV-373) : créer, publier,
/// convertir, exporter. Un seul par zone, pour que l'œil le trouve.
pub(crate) fn primary(text: impl Into<String>) -> Button<'static> {
    let text = RichText::new(text.into()).color(ON_ACCENT).strong();
    Button::new(text).fill(crate::look::ACCENT)
}
