//! L'onglet Extensions (SV-408) : une carte par extension active, son
//! état, et chacun de ses outils avec son formulaire.
//!
//! **Un appel à la fois par extension** : pendant qu'il court, la carte
//! dit lequel et offre Arrêter, qui tue le processus (ADR 0019) ; une
//! extension tombée offre Relancer. La dernière réponse reste sous la
//! carte jusqu'à la suivante.

use egui::{CollapsingHeader, RichText, ScrollArea, Spinner, Ui};

use super::form::{self, Field, Values};
use super::frames::Looking;
use super::{Lab, page};
use crate::extension::{
    Here, Manifest, Outcome, Place, RENDER, Request, Standing, Status, ToolSpec,
};
use crate::look::ACCENT;
use crate::window::style::{self, MUTED, TOLD};

/// Le titre de l'onglet.
pub(in crate::window) const EXTENSIONS: &str = "Extensions";
/// Le bouton qui appelle un outil.
pub(in crate::window) const RUN: &str = "Lancer";
/// Le bouton qui arrête l'appel en cours.
pub(in crate::window) const STOP: &str = "Arrêter";
/// Le bouton qui relance une extension tombée.
pub(super) const RESTART: &str = "Relancer";

/// Le formulaire d'un outil : ses champs, ce qui y est tapé, et ce qui
/// empêchait le dernier appel.
#[derive(Debug)]
pub(super) struct Sheet {
    fields: Vec<Field>,
    values: Values,
    told: Option<String>,
}

/// L'onglet, une carte par extension.
pub(super) fn show(ui: &mut Ui, lab: &mut Lab, (here, looking): (&Here, &Looking<'_>)) {
    let reports: Vec<(Manifest, Standing)> = lab
        .bench
        .reports()
        .into_iter()
        .map(|(manifest, standing)| (manifest.clone(), standing))
        .collect();
    ScrollArea::vertical()
        .id_salt("extensions")
        .auto_shrink([false, true])
        .show(ui, |ui| {
            for (index, (manifest, standing)) in reports.iter().enumerate() {
                style::card().show(ui, |ui| {
                    ui.set_width(ui.available_width());
                    card(ui, lab, (index, manifest, standing), (here, looking));
                });
                ui.add_space(6.0);
            }
        });
}

fn card(
    ui: &mut Ui,
    lab: &mut Lab,
    shown: (usize, &Manifest, &Standing),
    (here, looking): (&Here, &Looking<'_>),
) {
    let (index, manifest, standing) = shown;
    ui.label(RichText::new(&manifest.title).size(14.0).strong());
    status(ui, lab, index, standing);
    match manifest.pane.as_ref().map(|pane| (pane.place, &pane.title)) {
        Some((Place::Card, _)) => {
            ui.add_space(8.0);
            page::section(ui, lab, index, (here, looking));
            ui.separator();
        }
        Some((Place::Tab, title)) => {
            let said = format!("Son panneau est l'onglet « {title} ».");
            ui.label(RichText::new(said).size(style::DETAIL).color(MUTED));
        }
        None => {}
    }
    if !manifest.tools {
        return;
    }
    let ready = standing.status == Status::Ready;
    for tool in standing.tools.iter().filter(|tool| shown_as_form(tool)) {
        let key = (index, tool.name.clone());
        let sheet = lab.sheets.entry(key).or_insert_with(|| sheet(tool));
        if let Some(arguments) = tool_ui(ui, (index, tool), sheet, ready) {
            let request = Request {
                tool: tool.name.clone(),
                arguments,
            };
            lab.bench.call(index, request, here);
        }
    }
    if let Some((tool, outcome)) = &standing.last
        && manifest.pane.is_none()
    {
        ui.add_space(4.0);
        last(ui, (tool, &standing.tools), outcome);
    }
}

/// Vrai pour un outil qui se lance de son formulaire : ni l'outil des
/// blocs ni ceux du connecteur, que la fenêtre appelle elle-même (SV-498).
fn shown_as_form(tool: &ToolSpec) -> bool {
    tool.name != RENDER && !tool.name.starts_with("connector_")
}

fn status(ui: &mut Ui, lab: &Lab, index: usize, standing: &Standing) {
    ui.horizontal_wrapped(|ui| match &standing.status {
        Status::Starting => {
            ui.add(Spinner::new().size(12.0));
            ui.label(RichText::new("Lancement…").color(MUTED));
        }
        Status::Ready => {
            ui.label(RichText::new("Prête").color(ACCENT));
        }
        Status::Calling(tool) => {
            ui.add(Spinner::new().size(12.0));
            ui.label(format!("En cours : {}", titled(&standing.tools, tool)));
            if ui.button(STOP).clicked() {
                lab.bench.stop_or_restart(index, false);
            }
        }
        Status::Failed(reason) => {
            ui.label(RichText::new(format!("Arrêtée : {reason}")).color(TOLD));
            if ui.button(RESTART).clicked() {
                lab.bench.stop_or_restart(index, true);
            }
        }
    });
}

fn sheet(tool: &ToolSpec) -> Sheet {
    let fields = form::fields(&tool.schema, &tool.order);
    Sheet {
        values: form::initial(&fields),
        fields,
        told: None,
    }
}

/// L'outil replié sous son titre ; les arguments à envoyer quand Lancer
/// est cliqué et que le formulaire se lit.
fn tool_ui(
    ui: &mut Ui,
    (index, tool): (usize, &ToolSpec),
    sheet: &mut Sheet,
    ready: bool,
) -> Option<serde_json::Map<String, serde_json::Value>> {
    let title = if tool.title.is_empty() {
        &tool.name
    } else {
        &tool.title
    };
    let id = format!("{index}/{}", tool.name);
    CollapsingHeader::new(title)
        .id_salt(&id)
        .default_open(true)
        .show(ui, |ui| {
            if !tool.description.is_empty() {
                ui.label(RichText::new(&tool.description).color(MUTED));
            }
            form::draw(ui, &id, &sheet.fields, &mut sheet.values);
            if let Some(told) = &sheet.told {
                ui.label(RichText::new(told).color(TOLD));
            }
            let clicked = ui.add_enabled(ready, style::primary(RUN)).clicked();
            if !clicked {
                return None;
            }
            let read = form::arguments(&sheet.fields, &sheet.values);
            sheet.told = read.as_ref().err().cloned();
            read.ok()
        })
        .body_returned
        .flatten()
}

/// L'issue du dernier appel, sous ce qui l'a demandé ; l'outil y est dit
/// par son titre, son nom d'appel ne se lisant pas (« `multicam_cut` »).
pub(super) fn last(ui: &mut Ui, (tool, tools): (&str, &[ToolSpec]), outcome: &Outcome) {
    let (said, color) = match outcome {
        Outcome::Answered { text, error: false } => (text.clone(), None),
        Outcome::Answered { text, error: true } => (format!("Erreur : {text}"), Some(TOLD)),
        Outcome::Stopped => ("Arrêté.".to_owned(), Some(MUTED)),
        Outcome::TimedOut => ("Plus de 10 minutes : arrêté.".to_owned(), Some(TOLD)),
        Outcome::TooLarge => ("Réponse de plus de 1 Mio : refusée.".to_owned(), Some(TOLD)),
        Outcome::Lost(reason) => (format!("Perdu : {reason}"), Some(TOLD)),
    };
    let title = titled(tools, tool);
    ui.label(RichText::new(title).size(11.0).color(MUTED));
    let text = RichText::new(said);
    ui.label(color.map_or(text.clone(), |color| text.color(color)));
}

/// Le titre de l'outil `name`, son nom d'appel s'il n'est pas listé.
pub(super) fn titled<'a>(tools: &'a [ToolSpec], name: &'a str) -> &'a str {
    tools
        .iter()
        .find(|spec| spec.name == name)
        .map_or(name, |spec| spec.title.as_str())
}
