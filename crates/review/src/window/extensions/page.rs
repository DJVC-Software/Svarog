//! Le panneau qu'une extension déclare (SV-498) : un onglet à lui ou une
//! carte dans l'onglet Extensions, son en-tête (pastille, titre,
//! Actualiser), puis ses blocs.
//!
//! **Les blocs se demandent quand on les regarde** : à la première image
//! où le panneau se montre, après chaque outil appelé, et sur Actualiser.
//! Jamais plus d'un appel à la fois : tant qu'un appel court, rien ne part.

use egui::{
    Align, Align2, Color32, FontId, Layout, RichText, ScrollArea, Sense, Spinner, Ui, vec2,
};
use serde_json::Map;

use super::Lab;
use super::blocks::{self, Ready};
use super::frames::Looking;
use super::panel;
use crate::extension::{Drawn, Here, Manifest, Pane, RENDER, Request, Standing, Status};
use crate::window::style::{self, MUTED, TOLD};

/// Le bouton qui redemande les blocs.
pub(in crate::window) const REFRESH: &str = "Actualiser";

/// Le panneau de l'extension de rang `index`, seul dans son onglet.
pub(super) fn tab(
    ui: &mut Ui,
    lab: &mut Lab,
    index: usize,
    (here, looking): (&Here, &Looking<'_>),
) {
    ScrollArea::vertical()
        .id_salt(("panneau-extension", index))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            style::card().show(ui, |ui| {
                ui.set_width(ui.available_width());
                section(ui, lab, index, (here, looking));
            });
        });
}

/// Le panneau de l'extension de rang `index` : son en-tête, puis ses
/// blocs ou ce qui les remplace ; et ce qu'un bouton a rendu.
pub(super) fn section(
    ui: &mut Ui,
    lab: &mut Lab,
    index: usize,
    (here, looking): (&Here, &Looking<'_>),
) {
    let Some((manifest, standing)) = report(lab, index) else {
        return;
    };
    let Some(pane) = &manifest.pane else {
        return;
    };
    let idle = standing.status == Status::Ready;
    let refreshed = header(ui, pane, idle);
    if idle && (refreshed || standing.drawn == Drawn::Wanted) {
        lab.bench.call(index, render(), here);
    }
    ui.add_space(8.0);
    busy(ui, lab, index, &standing);
    let ready = Ready {
        tools: &standing.tools,
        idle,
    };
    let id = format!("panneau/{}", manifest.name);
    match &standing.drawn {
        Drawn::Wanted | Drawn::Asked => waiting(ui),
        Drawn::Refused(why) => {
            ui.label(RichText::new(format!("Panneau refusé : {why}")).color(TOLD));
        }
        Drawn::Shown(shown) => {
            if let Some(request) = blocks::show(ui, (&id, looking), shown, &ready) {
                lab.bench.call(index, request, here);
            }
        }
    }
    if let Some((tool, outcome)) = &standing.last {
        ui.add_space(12.0);
        panel::last(ui, (tool, &standing.tools), outcome);
    }
}

fn report(lab: &Lab, index: usize) -> Option<(Manifest, Standing)> {
    let reports = lab.bench.reports();
    let (manifest, standing) = reports.into_iter().nth(index)?;
    Some((manifest.clone(), standing))
}

fn render() -> Request {
    Request {
        tool: RENDER.to_owned(),
        arguments: Map::new(),
    }
}

/// La pastille et le titre, Actualiser à droite ; vrai s'il est cliqué.
fn header(ui: &mut Ui, pane: &Pane, idle: bool) -> bool {
    ui.horizontal(|ui| {
        pastille(ui, pane.glyph, pane.color);
        ui.label(RichText::new(&pane.title).size(style::HEADING).strong());
        ui.with_layout(Layout::right_to_left(Align::Center), |ui| {
            ui.add_enabled(idle, egui::Button::new(REFRESH).min_size(vec2(0.0, 24.0)))
                .on_hover_text("Redemande le contenu du panneau à l'extension.")
                .on_disabled_hover_text("Un appel est en cours.")
                .clicked()
        })
        .inner
    })
    .inner
}

/// La lettre de l'extension sur sa teinte, dans un carré de la hauteur
/// d'une ligne : la pastille du guide de design (§ 7).
fn pastille(ui: &mut Ui, letter: char, [r, g, b]: [u8; 3]) {
    let side = ui.text_style_height(&egui::TextStyle::Body) + 4.0;
    let (rect, _) = ui.allocate_exact_size(vec2(side, side), Sense::hover());
    let painter = ui.painter();
    painter.rect_filled(rect, 4.0, Color32::from_rgb(r, g, b));
    painter.text(
        rect.center(),
        Align2::CENTER_CENTER,
        letter,
        FontId::proportional(side * 0.62),
        style::ON_ACCENT,
    );
}

/// Ce qui court, s'il ne s'agit pas des blocs eux-mêmes ; une extension
/// arrêtée, pourquoi, et de quoi la relancer.
fn busy(ui: &mut Ui, lab: &Lab, index: usize, standing: &Standing) {
    match &standing.status {
        Status::Calling(tool) if tool != RENDER => {
            ui.horizontal(|ui| {
                ui.add(Spinner::new().size(12.0));
                ui.label(
                    RichText::new(format!(
                        "En cours : {}",
                        panel::titled(&standing.tools, tool)
                    ))
                    .color(MUTED),
                );
            });
            ui.add_space(8.0);
        }
        Status::Failed(reason) => {
            ui.horizontal_wrapped(|ui| {
                ui.label(RichText::new(format!("Arrêtée : {reason}")).color(TOLD));
                if ui.button(panel::RESTART).clicked() {
                    lab.bench.stop_or_restart(index, true);
                }
            });
            ui.add_space(8.0);
        }
        _ => {}
    }
}

fn waiting(ui: &mut Ui) {
    ui.horizontal(|ui| {
        ui.add(Spinner::new().size(12.0));
        ui.label(RichText::new("Chargement…").color(MUTED));
    });
}
