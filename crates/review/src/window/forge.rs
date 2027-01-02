//! L'onglet « Générer » des sources (SV-472) : le fil de chat en haut, une
//! carte par résultat (`forge/card.rs`) ; au-dessus du champ, la sorte, le
//! fournisseur parmi ceux branchés qui la font, la durée et la voix s'il
//! les prend, l'exemple (`forge/example.rs`) et le coût annoncé ; puis le
//! champ et Envoyer, seul bouton plein de la zone.
//!
//! **Ce que le fournisseur ne prend pas ne se propose pas** : pas de durée
//! sans bornes, pas de voix sans champ ; un exemple qu'il ne prend pas se
//! dit à la place de la zone de l'exemple.

mod card;
mod example;
mod write;
mod written;

use egui::{ComboBox, RichText, ScrollArea, Slider, TextEdit, Ui};

use super::Ask;
use super::style::{self, MUTED, TOLD};
use crate::forge::{self, Forge};
use crate::look::ACCENT;
use crate::provider::{Capability, Offer, Terms};
use crate::shelf::Shelves;

/// Le titre de l'onglet.
pub(super) const GENERATE: &str = "Générer";
/// Le bouton qui envoie la demande.
pub(super) const SEND: &str = "Envoyer";
/// Les sortes qu'on y génère, dans l'ordre des boutons : la capacité,
/// vrai pour un style de titre (SV-473), et le nom du bouton.
const KINDS: [(Capability, bool, &str); 5] = [
    (Capability::Voice, false, "Voix"),
    (Capability::Effect, false, "Bruitage"),
    (Capability::Music, false, "Musique"),
    (Capability::Text, false, "Texte"),
    (Capability::Text, true, "Style de texte"),
];
/// La hauteur que le formulaire garde sous le fil ; celui de l'écriture,
/// avec sa chaîne, ses exemples et ce qui part, en garde plus.
const FORM: f32 = 290.0;
const WRITING_FORM: f32 = 610.0;

/// Ce que le formulaire lit des fournisseurs, le temps d'une image.
struct Seen {
    offers: Vec<Offer>,
    /// Le compte choisi, et ce qu'il accepte.
    chosen: Option<(Offer, Terms)>,
}

/// L'onglet, avec la bibliothèque et le nombre de titres choisis sur la
/// timeline, et ce que son dernier clic demande à la fenêtre.
pub(super) fn show(
    ui: &mut Ui,
    forge: &mut Forge,
    (mut shelves, titles): (Option<&mut Shelves>, usize),
) -> Option<Ask> {
    let seen = seen(forge);
    let kept = if forge.draft.kind == Capability::Text {
        WRITING_FORM
    } else {
        FORM
    };
    let height = (ui.available_height() - kept).max(80.0);
    let asked = ScrollArea::vertical()
        .id_salt("fil-generer")
        .max_height(height)
        .auto_shrink([false, false])
        .stick_to_bottom(true)
        .show(ui, |ui| {
            card::thread(ui, forge, (shelves.as_deref_mut(), titles))
        })
        .inner;
    ui.separator();
    form(ui, forge, &seen, shelves);
    asked
}

/// Les fournisseurs qui font la sorte choisie, et ce que le choisi prend.
fn seen(forge: &Forge) -> Seen {
    let Ok(providers) = forge.providers().try_borrow() else {
        return Seen {
            offers: Vec::new(),
            chosen: None,
        };
    };
    let kind = forge.draft.kind;
    let offers = providers.able(kind);
    let offer = offers
        .iter()
        .find(|offer| Some(&offer.account) == forge.draft.account.as_ref())
        .or_else(|| offers.first())
        .cloned();
    let chosen = offer.map(|offer| {
        let terms = providers.terms(&offer.account, kind);
        (offer, terms)
    });
    Seen { offers, chosen }
}

/// La sorte, le fournisseur, ses réglages, l'exemple, le coût et le champ.
fn form(ui: &mut Ui, forge: &mut Forge, seen: &Seen, shelves: Option<&mut Shelves>) {
    kinds(ui, forge);
    let Some((offer, terms)) = &seen.chosen else {
        let kind = forge.draft.kind.name().to_lowercase();
        let none = format!("Aucun fournisseur branché ne fait : {kind}. Réglages › Fournisseurs.");
        ui.label(RichText::new(none).color(TOLD));
        return;
    };
    provider(ui, forge, &seen.offers, offer);
    if forge.draft.kind == Capability::Text {
        write::show(ui, forge);
    } else {
        knobs(ui, forge, terms);
        example::show(ui, forge, terms, shelves);
    }
    ui.label(
        RichText::new(terms.cost(&forge.draft.prompt))
            .size(style::DETAIL)
            .color(MUTED),
    );
    field(ui, forge);
}

/// Voix, Bruitage, Musique, Texte, Style de texte : cinq pastilles.
fn kinds(ui: &mut Ui, forge: &mut Forge) {
    ui.horizontal_wrapped(|ui| {
        for (kind, style, name) in KINDS {
            let draft = &forge.draft;
            let chosen =
                draft.kind == kind && (kind != Capability::Text || draft.writing.style == style);
            let text = RichText::new(name).size(12.5);
            let text = if chosen { text.color(ACCENT) } else { text };
            if ui.add(egui::Button::selectable(chosen, text)).clicked() && !chosen {
                if forge.draft.kind != kind {
                    forge.draft.account = None;
                }
                forge.draft.kind = kind;
                forge.draft.writing.style = style;
            }
        }
    });
}

/// Le choix du fournisseur.
fn provider(ui: &mut Ui, forge: &mut Forge, offers: &[Offer], chosen: &Offer) {
    ui.horizontal(|ui| {
        ui.label(RichText::new("Fournisseur").color(MUTED));
        ComboBox::from_id_salt("fournisseur-generer")
            .selected_text(&chosen.name)
            .show_ui(ui, |ui| {
                for offer in offers {
                    let on = offer.account == chosen.account;
                    if ui.selectable_label(on, &offer.name).clicked() {
                        forge.draft.account = Some(offer.account.clone());
                    }
                }
            });
    });
}

/// La durée et la voix, si le fournisseur les prend.
fn knobs(ui: &mut Ui, forge: &mut Forge, terms: &Terms) {
    if let Some(bounds) = terms.millis {
        duration(ui, forge, bounds);
    }
    let Some(voice) = terms.voice else {
        return;
    };
    ui.horizontal(|ui| {
        ui.label(RichText::new("Voix").color(MUTED));
        if voice.choices.is_empty() {
            let edit = TextEdit::singleline(&mut forge.draft.voice).hint_text(voice.hint);
            ui.add(edit.desired_width(f32::INFINITY));
            return;
        }
        let shown = if forge.draft.voice.is_empty() {
            "par défaut"
        } else {
            &forge.draft.voice
        };
        ComboBox::from_id_salt("voix-generer")
            .selected_text(shown.to_owned())
            .show_ui(ui, |ui| {
                for choice in voice.choices {
                    ui.selectable_value(&mut forge.draft.voice, (*choice).to_owned(), *choice);
                }
            });
    });
}

/// La durée demandée, entre `least` et `most` millisecondes ; décochée,
/// le fournisseur choisit la sienne.
fn duration(ui: &mut Ui, forge: &mut Forge, (least, most): (u32, u32)) {
    ui.horizontal(|ui| {
        let mut fixed = forge.draft.seconds.is_some();
        ui.checkbox(&mut fixed, "Durée")
            .on_hover_text("Sans durée, le fournisseur choisit la sienne");
        let range = forge::seconds(least)..=forge::seconds(most);
        let mut seconds = forge.draft.seconds.unwrap_or(*range.start());
        ui.add_enabled(
            fixed,
            Slider::new(&mut seconds, range)
                .custom_formatter(|value, _| decimal(value))
                .custom_parser(parsed)
                .suffix(" s")
                .logarithmic(true),
        );
        forge.draft.seconds = fixed.then_some(seconds);
    });
}

/// Le champ de la demande et Envoyer ; ce qui l'empêche de partir.
fn field(ui: &mut Ui, forge: &mut Forge) {
    let hint = match (forge.draft.kind, forge.draft.writing.style) {
        (Capability::Voice, _) => "La phrase à dire",
        (Capability::Music, _) => "Une musique lo-fi de 30 s qui monte à la fin",
        (Capability::Text, false) => "Trois accroches pour une vidéo sur le pain au levain",
        (Capability::Text, true) => "Un titre néon qui entre en pop, lisible sur fond sombre",
        _ => "Un whoosh court",
    };
    let edit = TextEdit::multiline(&mut forge.draft.prompt)
        .hint_text(hint)
        .desired_rows(2)
        .desired_width(f32::INFINITY);
    ui.add(edit);
    let empty = forge.draft.prompt.trim().is_empty();
    let send = ui
        .add_enabled(!empty, style::primary(SEND))
        .on_disabled_hover_text("Décrire la demande d'abord");
    if send.clicked() {
        forge.told = forge.send().err();
    }
    if let Some(told) = &forge.told {
        ui.label(RichText::new(told).color(TOLD));
    }
}

/// `value` à deux décimales, virgule à la française (guide de design,
/// § 4) : le curseur d'egui écrirait un point.
fn decimal(value: f64) -> String {
    format!("{value:.2}").replace('.', ",")
}

/// Un nombre tapé dans le curseur, virgule ou point.
fn parsed(text: &str) -> Option<f64> {
    text.trim().replace(',', ".").parse().ok()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_duration_is_written_with_a_decimal_comma_and_read_back() {
        assert_eq!(decimal(0.5), "0,50");
        assert_eq!(parsed("1,25"), Some(1.25));
        assert_eq!(parsed(" 2.5 "), Some(2.5));
        assert_eq!(parsed("deux"), None);
    }
}
