//! Les blocs d'un panneau d'extension (SV-498), dessinés par la fenêtre
//! dans son style (docs/design/README.md) : les tailles et les teintes du
//! guide, la grille de 4 points, un seul bouton plein par panneau.
//!
//! **Un bouton n'appelle qu'un outil que l'extension publie** : un outil
//! absent de sa liste grise le bouton, sa raison au survol. Pendant un
//! appel, tous les boutons sont grisés : la fenêtre n'en envoie qu'un à
//! la fois.

use egui::{Grid, Label, RichText, ScrollArea, Ui};

use super::chart;
use super::frames::{self, Looking};
use crate::extension::{Action, Block, Request, Tone, ToolSpec};
use crate::window::style::{self, MUTED, TOLD};

/// L'écart vertical entre deux blocs : la grille de 4 points.
const GAP: f32 = 12.0;

/// Ce dont les boutons ont besoin : les outils que l'extension publie, et
/// si elle est prête à en recevoir un appel.
pub(super) struct Ready<'a> {
    pub(super) tools: &'a [ToolSpec],
    pub(super) idle: bool,
}

/// Les blocs l'un sous l'autre ; l'appel qu'un bouton cliqué demande.
pub(super) fn show(
    ui: &mut Ui,
    (id, looking): (&str, &Looking<'_>),
    blocks: &[Block],
    ready: &Ready<'_>,
) -> Option<Request> {
    let mut asked = None;
    // L'action principale est la première marquée : les suivantes restent
    // neutres, pour qu'un panneau n'ait jamais deux boutons pleins.
    let mut primary = true;
    for (index, block) in blocks.iter().enumerate() {
        if index > 0 {
            ui.add_space(GAP);
        }
        match block {
            Block::Text { text, tone } => written(ui, text, *tone),
            Block::Table { columns, rows } => table(ui, (id, index), columns, rows),
            Block::Chart(drawn) => chart::show(ui, (id, index), drawn),
            Block::Buttons(actions) => {
                if let Some(request) = buttons(ui, actions, ready, &mut primary) {
                    asked = Some(request);
                }
            }
            Block::Frames(shown) => {
                if let Some(request) = frames::show(ui, shown, ready, looking) {
                    asked = Some(request);
                }
            }
        }
    }
    asked
}

fn written(ui: &mut Ui, text: &str, tone: Tone) {
    match tone {
        Tone::Title => {
            ui.label(RichText::new(text).size(style::HEADING).strong());
        }
        Tone::Body => {
            ui.label(text);
        }
        Tone::Detail => {
            ui.label(RichText::new(text).size(style::DETAIL).color(MUTED));
        }
        Tone::Told => {
            ui.label(RichText::new(text).color(TOLD));
        }
    }
}

/// Le tableau, ses titres en retrait ; il défile s'il est plus large que
/// le panneau, rien n'est coupé.
fn table(ui: &mut Ui, (id, index): (&str, usize), columns: &[String], rows: &[Vec<String>]) {
    ScrollArea::horizontal()
        .id_salt(("bloc-tableau-defile", id, index))
        .auto_shrink([false, true])
        .show(ui, |ui| {
            Grid::new(("bloc-tableau", id, index))
                .num_columns(columns.len())
                .spacing([16.0, 8.0])
                .striped(true)
                .show(ui, |ui| {
                    for column in columns {
                        ui.label(RichText::new(column).size(style::DETAIL).color(MUTED));
                    }
                    ui.end_row();
                    for row in rows {
                        for cell in row {
                            ui.add(Label::new(cell.as_str()).extend());
                        }
                        ui.end_row();
                    }
                });
        });
}

/// La rangée de boutons ; l'appel du bouton cliqué.
fn buttons(
    ui: &mut Ui,
    actions: &[Action],
    ready: &Ready<'_>,
    primary: &mut bool,
) -> Option<Request> {
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing.x = 8.0;
        for action in actions {
            let known = ready.tools.iter().any(|tool| tool.name == action.tool);
            let full = action.primary && std::mem::take(primary);
            let button = if full {
                style::primary(&action.label)
            } else {
                egui::Button::new(&action.label)
            };
            let response = ui
                .add_enabled(known && ready.idle, button.min_size(egui::vec2(0.0, 24.0)))
                .on_disabled_hover_text(if known {
                    "Un appel est en cours."
                } else {
                    "L'extension ne publie pas cet outil."
                });
            if response.clicked() {
                asked = Some(Request {
                    tool: action.tool.clone(),
                    arguments: action.arguments.clone(),
                });
            }
        }
    });
    asked
}
