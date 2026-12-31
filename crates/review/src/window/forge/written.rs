//! Les cartes de l'écriture (SV-473) : un texte écrit se pose d'un clic
//! comme titre à la tête de lecture, en légende de Diffusion › Publier, ou
//! dans le presse-papiers ; un style se pose sur les titres choisis, ou se
//! garde parmi les préréglages du panneau « Textes ». L'un et l'autre se
//! reprennent : Encore, Variante.

use egui::{Color32, RichText, Ui};
use svarog_timeline::TextLayer;

use super::super::Ask;
use super::super::lettering::kept::{apply, swatch};
use super::super::style::{self, MUTED};
use super::card::Gesture;
use crate::domain::Styling;
use crate::forge::{Forge, Outcome, Request, Turn};
use crate::look::ACCENT;

/// Le bouton qui pose un texte comme titre.
pub(in crate::window) const AS_TITLE: &str = "Poser comme titre";
/// Le bouton qui en fait la légende d'une publication.
pub(in crate::window) const AS_CAPTION: &str = "Légende de publication";
/// Le bouton qui le copie.
pub(in crate::window) const COPY: &str = "Copier";
/// Le bouton qui garde un style parmi les préréglages.
pub(in crate::window) const KEEP: &str = "Garder dans Textes";

/// Le nom de la sorte d'une demande, sur sa carte.
pub(super) fn kind(request: &Request) -> &'static str {
    if request.writing.style {
        "Style de texte"
    } else {
        request.kind.name()
    }
}

/// Un texte écrit : lui, et ses gestes.
pub(super) fn words(ui: &mut Ui, turn: &Turn, text: &str) -> Option<Gesture> {
    ui.label(RichText::new(text).color(ACCENT));
    let long = text.chars().count() > TextLayer::MAX_CONTENT_CHARS;
    let mut gesture = None;
    ui.horizontal_wrapped(|ui| {
        let title = ui
            .add_enabled(!long, egui::Button::new(AS_TITLE))
            .on_hover_text("Un titre à la tête de lecture")
            .on_disabled_hover_text("Trop long pour un titre : 2 000 caractères au plus");
        if title.clicked() {
            gesture = Some(Gesture::Title(turn.id));
        }
        if ui
            .button(AS_CAPTION)
            .on_hover_text("Dans Diffusion › Publier")
            .clicked()
        {
            gesture = Some(Gesture::Caption(turn.id));
        }
        if ui.button(COPY).clicked() {
            ui.ctx().copy_text(text.to_owned());
        }
    });
    retake(ui, turn).or(gesture)
}

/// Un style écrit : son aperçu, ses réglages, et ses gestes.
pub(super) fn styled(
    ui: &mut Ui,
    turn: &Turn,
    styling: &Styling,
    titles: usize,
) -> Option<Gesture> {
    ui.horizontal(|ui| {
        swatch(ui, styling);
        ui.label(RichText::new(&styling.name).color(Color32::from_gray(225)));
    });
    ui.label(
        RichText::new(summary(styling))
            .size(style::DETAIL)
            .color(MUTED),
    );
    let mut gesture = None;
    ui.horizontal_wrapped(|ui| {
        if apply(ui, titles).clicked() {
            gesture = Some(Gesture::Apply(turn.id));
        }
        if ui.button(KEEP).clicked() {
            gesture = Some(Gesture::Keep(turn.id));
        }
    });
    retake(ui, turn).or(gesture)
}

/// Encore et Variante.
fn retake(ui: &mut Ui, turn: &Turn) -> Option<Gesture> {
    ui.horizontal(|ui| {
        let again = ui
            .button(super::card::AGAIN)
            .on_hover_text("La même demande, une autre prise");
        let vary = ui
            .button(super::card::VARY)
            .on_hover_text("Remettre la demande dans le champ");
        if again.clicked() {
            Some(Gesture::Again(turn.id))
        } else {
            vary.clicked().then_some(Gesture::Vary(turn.id))
        }
    })
    .inner
}

/// Ce que le style règle, en une ligne.
fn summary(styling: &Styling) -> String {
    let mut parts = vec![format!("{} px", styling.size_px), styling.color.to_string()];
    if let Some(family) = &styling.font_family {
        parts.insert(0, family.clone());
    }
    if styling.bold {
        parts.push("gras".into());
    }
    if let Some(stroke) = styling.outline {
        parts.push(format!("contour {} px", stroke.width_px));
    }
    if styling.shadow.is_some() {
        parts.push("ombre".into());
    }
    if styling.plate.is_some() {
        parts.push("fond".into());
    }
    let named = |animation: svarog_timeline::Animation| {
        let kind = serde_json::to_value(animation.kind).unwrap_or_default();
        kind.as_str().unwrap_or_default().to_owned()
    };
    if let Some(entrance) = styling.motion.entrance {
        parts.push(format!("entrée {}", named(entrance)));
    }
    if let Some(exit) = styling.motion.exit {
        parts.push(format!("sortie {}", named(exit)));
    }
    parts.join(" · ")
}

/// Ce qu'un geste d'une carte d'écriture fait ; ce qu'il demande à la
/// fenêtre.
pub(super) fn act(forge: &mut Forge, gesture: Gesture, id: u32) -> Option<Ask> {
    let outcome = forge.thread.turn(id)?.outcome.clone();
    match (gesture, outcome) {
        (Gesture::Title(_), Outcome::Written(text)) => Some(Ask::Words(text)),
        (Gesture::Caption(_), Outcome::Written(text)) => {
            forge.caption = Some(text);
            None
        }
        (Gesture::Apply(_), Outcome::Styled(styling)) => Some(Ask::Restyle(Box::new(styling))),
        (Gesture::Keep(_), Outcome::Styled(styling)) => {
            forge.told = Some(forge.writer.keep(&styling));
            None
        }
        _ => None,
    }
}
