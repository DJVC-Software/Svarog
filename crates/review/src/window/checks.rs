//! Le panneau « Contrôle » (SV-450), sous son onglet du panneau de
//! gauche : « Contrôler » demande au serveur le contrôle du mix sous les
//! seuils réglés plus bas (`limits.rs`) ; chaque alerte se lit en une
//! ligne, ce qu'elle reproche puis son passage et sa valeur, et un clic y
//! mène la tête de lecture et choisit ses clips.
//!
//! **Le panneau reste ouvert pendant qu'on corrige** : il est à gauche,
//! pas dans l'inspecteur, que le clic sur une alerte remplit des clips
//! choisis. Une alerte d'avant la dernière écriture le dit, sans
//! disparaître : rien ne prouve qu'elle soit corrigée avant le contrôle
//! suivant.

mod advice;
mod forecast;
mod limits;
mod measured;
mod slot;

use egui::text::LayoutJob;
use egui::{Button, FontId, RichText, ScrollArea, TextFormat, Ui};
use svarog_timeline::Timecode;

use super::Ask;
use super::style::{self, DETAIL, MUTED, TOLD};
use crate::domain::{Checked, Concern, Desk, Flag};
use crate::insight::Lessons;

#[cfg(test)]
pub(super) use advice::{BEFORE, SLOT};
#[cfg(test)]
pub(super) use forecast::FORESEEN;
pub(super) use limits::Limits;
#[cfg(test)]
pub(super) use slot::DAY;

/// Le titre de l'onglet.
pub(super) const CHECKS: &str = "Contrôle";
/// Le bouton qui lance le contrôle.
pub(super) const RUN: &str = "Contrôler";
/// Ce que son survol explique.
const RUN_HINT: &str = "Rend le son du montage, le mesure, et cherche les erreurs de mix";
/// Ce qui se lit avant le premier contrôle.
const NEVER: &str = "Aucun contrôle depuis l'ouverture.";
/// Ce qui se lit d'un contrôle sans alerte.
pub(super) const CLEAN: &str = "Aucune alerte.";
/// Ce qui se lit d'un contrôle fait sur une scène d'avant.
pub(super) const STALE: &str = "Le montage a changé depuis ce contrôle.";

/// L'onglet et ses seuils.
#[derive(Debug, Default)]
pub(super) struct Checks {
    /// Vrai si le panneau est montré.
    pub(super) open: bool,
    /// Les seuils réglés.
    pub(super) limits: Limits,
    /// Le réseau visé, le mot-clé et la légende (SV-439).
    aiming: advice::Aiming,
    /// Le préréglage choisi au panneau d'export, que les conseils visent
    /// tant qu'aucun réseau n'est choisi ici.
    pub(super) exported: Option<String>,
    /// Les constats mesurés sur les posts, que Diffusion donne.
    pub(super) lessons: Lessons,
}

/// Le panneau ; ce que « Contrôler » ou le clic d'une alerte demande.
pub(super) fn show(ui: &mut Ui, desk: &Desk, checks: &mut Checks, free: bool) -> Option<Ask> {
    let run = ui
        .add_enabled(free, style::primary(RUN))
        .on_hover_text(RUN_HINT)
        .on_disabled_hover_text("Un appel est en cours")
        .clicked();
    let aim = checks.aiming.aim(checks.exported.as_deref());
    let asked = run.then(|| Ask::Check(checks.limits.thresholds(), Some(aim)));
    ui.add_space(8.0);
    // Une seule zone qui défile : les alertes, les conseils et les seuils
    // tiennent ensemble dans la hauteur du panneau.
    let spotted = ScrollArea::vertical()
        .show(ui, |ui| {
            let spotted = match desk.checked() {
                None => {
                    ui.label(RichText::new(NEVER).color(MUTED));
                    None
                }
                Some(checked) => report(ui, desk, checked),
            };
            ui.add_space(16.0);
            let advised = advice::show(ui, desk, checks, free);
            ui.add_space(16.0);
            limits::show(ui, &mut checks.limits);
            spotted.or(advised)
        })
        .inner;
    asked.or(spotted)
}

/// Les mesures, puis les alertes de `checked` ; le clic d'une alerte.
fn report(ui: &mut Ui, desk: &Desk, checked: &Checked) -> Option<Ask> {
    if let Some(levels) = levels(checked) {
        ui.label(RichText::new(levels).color(MUTED));
    }
    if checked.stale(desk) {
        ui.label(RichText::new(STALE).color(TOLD));
    }
    if checked.flags.is_empty() {
        ui.label(CLEAN);
        return None;
    }
    let mut asked = None;
    for flag in &checked.flags {
        if row(ui, flag) {
            asked = Some(Ask::Spot(flag.span.start(), flag.clips.clone()));
        }
    }
    if checked.count > checked.flags.len() {
        let more = checked.count - checked.flags.len();
        ui.label(RichText::new(format!("et {more} autres")).color(MUTED));
    }
    asked
}

/// « Sonie −14,2 LUFS · crête −12,6 dBTP », ce que la mesure a lu.
fn levels(checked: &Checked) -> Option<String> {
    let loudness = checked
        .integrated
        .map(|lufs| format!("Sonie {} LUFS", tenths(lufs)))?;
    Some(match checked.true_peak {
        Some(peak) => format!("{loudness} · crête {} dBTP", tenths(peak)),
        None => loudness,
    })
}

/// La ligne d'une alerte, deux lignes de texte ; vrai si elle est
/// cliquée.
fn row(ui: &mut Ui, flag: &Flag) -> bool {
    let (title, value) = said(flag.concern);
    let mut job = LayoutJob::default();
    let strong = TextFormat::simple(FontId::proportional(12.5), ui.visuals().text_color());
    job.append(title, 0.0, strong);
    let span = format!("\n{} → {}", flag.span.start(), flag.span.end());
    let detail = match value {
        Some(value) => format!("{span} · {value}"),
        None => span,
    };
    job.append(
        &detail,
        0.0,
        TextFormat::simple(FontId::proportional(DETAIL), MUTED),
    );
    let button = Button::selectable(false, job).min_size(egui::vec2(ui.available_width(), 24.0));
    ui.add(button)
        .on_hover_text("Mener la tête de lecture au passage et choisir ses clips")
        .clicked()
}

/// Ce qu'une alerte reproche, en clair, et sa valeur avec son unité.
pub(super) fn said(concern: Concern) -> (&'static str, Option<String>) {
    match concern {
        Concern::VoiceOverlap => ("Voix qui se chevauchent", None),
        Concern::DialogueGap => ("Blanc dans le dialogue", None),
        Concern::MusicNotDucked(drop) => (
            "Musique pas assez baissée sous la voix",
            Some(format!("baisse de {drop} dB")),
        ),
        Concern::EffectOffMarker(offset) => ("Bruitage loin de son marqueur", Some(millis(offset))),
        Concern::Loudness(lufs) => (
            "Sonie hors de la cible",
            Some(format!("{} LUFS", tenths(lufs))),
        ),
        Concern::TruePeak(peak) => (
            "Crête vraie trop haute",
            Some(format!("{} dBTP", tenths(peak))),
        ),
    }
}

/// `tenths` dixièmes, à la française : « −14,2 ».
fn tenths(tenths: i32) -> String {
    let sign = if tenths < 0 { "\u{2212}" } else { "" };
    let tenths = tenths.unsigned_abs();
    format!("{sign}{},{}", tenths / 10, tenths % 10)
}

/// Un écart en millisecondes signées : « +80 ms », « −120 ms ».
fn millis(offset: Timecode) -> String {
    let millis = i128::from(offset.num()) * 1_000 / i128::from(offset.den().get());
    let sign = if millis < 0 { "\u{2212}" } else { "+" };
    format!("{sign}{} ms", millis.unsigned_abs())
}

impl super::Window {
    /// Les constats mesurés sur les posts, que Diffusion tient à jour
    /// (SV-436) : ils passent devant le consensus dans les conseils avant
    /// publication (SV-439).
    pub fn learn(&mut self, lessons: Lessons) {
        self.checks.lessons = lessons;
    }
}
