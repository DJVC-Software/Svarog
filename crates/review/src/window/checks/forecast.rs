//! La prévision du brouillon dans « Avant de publier » (SV-463) : ce
//! qu'un post comme ce montage va avec sur les posts de l'utilisateur,
//! rapporté à l'ordinaire de son compte, en fréquences naturelles, puis
//! les leviers du montage, chacun un clic vers l'endroit à changer — le
//! début pour l'ouverture — ou, pour le créneau, le créneau à prévoir
//! (SV-480).
//!
//! **Le langage de la corrélation** : « va avec », jamais « fera ». La
//! phrase sous la prévision dit ce que le modèle n'explique pas, chiffre
//! à l'appui : le montage n'est qu'une part de ce qui fait les vues.

use egui::text::LayoutJob;
use egui::{Button, FontId, RichText, TextFormat, Ui};
use svarog_timeline::Timecode;

use super::super::style::{DETAIL, MUTED, TOLD};
use crate::domain::{Forecast, ItemId, Lever, Outlook, Slot};

/// Le titre de la prévision.
pub(in crate::window) const FORESEEN: &str = "Prévision sur tes posts";
/// Ce que le survol du levier du créneau explique.
const SLOT_HINT: &str = "Une corrélation sur tes posts, pas une promesse. Clic : prévoir ce \
                         créneau";
/// Ce que le survol d'un levier explique.
const LEVER_HINT: &str = "Une corrélation sur tes posts, pas une promesse. Clic : l'endroit du \
                          montage à changer";

/// Ce que le clic d'un levier demande.
pub(super) enum Picked {
    /// La tête de lecture à l'endroit du montage, et ses clips.
    Spot(Timecode, Vec<ItemId>),
    /// Ce créneau prévu.
    Slot(Slot),
}

/// La prévision pour le réseau `network` ; le clic d'un levier.
pub(super) fn show(ui: &mut Ui, network: &str, forecast: &Forecast) -> Option<Picked> {
    ui.add_space(8.0);
    ui.label(RichText::new(format!("{FORESEEN} {network}")).strong());
    match forecast {
        Forecast::Silent { reason, posts } => {
            ui.label(RichText::new(silence(reason, *posts)).color(TOLD));
            None
        }
        Forecast::Told(outlook) => told(ui, outlook),
    }
}

/// Pourquoi rien n'est prévu.
fn silence(reason: &str, posts: Option<usize>) -> String {
    let why = match reason {
        "no_network" => "le carré ne vise aucun réseau de Diffusion.".to_owned(),
        "no_analysis" => "Diffusion n'a pas encore analysé tes posts.".to_owned(),
        "too_few_posts" => format!(
            "il faut 30 posts terminés sur ce réseau, il y en a {}.",
            posts.unwrap_or_default()
        ),
        "empty_timeline" => "le montage est vide.".to_owned(),
        _ => "le modèle ne s'est pas réglé sur tes posts.".to_owned(),
    };
    format!("Rien n'est prévu : {why}")
}

/// La prévision, son avertissement, et les leviers.
fn told(ui: &mut Ui, outlook: &Outlook) -> Option<Picked> {
    let (low, high) = outlook.interval;
    ui.label(format!(
        "8 fois sur 10, un post comme ça fait entre {} et {} de ton ordinaire (médiane {}).",
        times(low),
        times(high),
        times(outlook.median)
    ));
    let explained = outlook.explained.clamp(0, 100);
    let warning = format!(
        "Le montage n'explique qu'une partie : sur tes {} posts terminés, ce que le modèle \
         connaît prédit {explained}\u{a0}% des écarts ; le sujet, le moment et le hasard font le \
         reste. Ce qui est allé avec plus de vues, pas une promesse.",
        outlook.posts
    );
    ui.label(RichText::new(warning).size(DETAIL).color(MUTED));
    if outlook.levers.is_empty() {
        let none = "Aucun levier au moins probable sur tes posts.";
        ui.label(RichText::new(none).size(DETAIL).color(MUTED));
        return None;
    }
    let mut asked = None;
    for lever in &outlook.levers {
        if row(ui, lever) {
            let at = lever.at.unwrap_or(Timecode::ZERO);
            asked = Some(match lever.slot {
                Some(slot) => Picked::Slot(slot),
                None => Picked::Spot(at, lever.items.clone()),
            });
        }
    }
    asked
}

/// La ligne d'un levier, deux lignes de texte ; vrai si elle est
/// cliquée.
fn row(ui: &mut Ui, lever: &Lever) -> bool {
    let mut job = LayoutJob::default();
    let strong = TextFormat::simple(FontId::proportional(12.5), ui.visuals().text_color());
    job.append(
        &format!("{} : {}", factor(&lever.factor), lever.to),
        0.0,
        strong,
    );
    let instead = match &lever.from {
        Some(from) => format!("au lieu de {from} · "),
        None => "à l'heure moyenne de tes posts · ".to_owned(),
    };
    let (low, high) = lever.interval;
    let detail = format!(
        "\n{instead}va avec {} tes vues ({} à {}, à 80\u{a0}%) · {}",
        times(lever.effect),
        times(low),
        times(high),
        lever.word
    );
    job.append(
        &detail,
        0.0,
        TextFormat::simple(FontId::proportional(DETAIL), MUTED),
    );
    job.wrap.max_width = ui.available_width() - 8.0;
    let button = Button::selectable(false, job).min_size(egui::vec2(ui.available_width(), 24.0));
    let hint = if lever.slot.is_some() {
        SLOT_HINT
    } else {
        LEVER_HINT
    };
    ui.add(button).on_hover_text(hint).clicked()
}

/// Le nom d'un facteur, par son code ; le code même pour un facteur
/// qu'un serveur plus récent ajouterait.
fn factor(code: &str) -> &str {
    match code {
        "duration" => "Durée",
        "cuts" => "Cadence des coupes",
        "subtitles" => "Sous-titres",
        "music" => "Musique",
        "hook" => "Ouverture, accroche",
        "opening_text" => "Ouverture, texte avant 3 s",
        "opening_voice" => "Ouverture, voix avant 3 s",
        "opening_cut" => "Ouverture, coupe avant 3 s",
        "slot" => "Créneau",
        other => other,
    }
}

/// Un rapport en centièmes, au dixième, à la française : « ×1,8 ».
fn times(hundredths: u32) -> String {
    let tenths = (hundredths + 5) / 10;
    format!("×{},{}", tenths / 10, tenths % 10)
}
