//! Les réglages d'un effet d'extension (SV-510), un par paramètre de son
//! manifeste : un nombre borné est un curseur avec unité (`gauge.rs`), un
//! booléen une bascule, une couleur un champ `#rrggbb` validé d'Entrée,
//! un choix une liste. Une valeur absente du clip se montre à son défaut.

use egui::{Button, ComboBox, Id, TextEdit, Ui};
use svarog_render::{EffectDef, Param, Shape};
use svarog_timeline::{EffectToken, EffectValue, ExtensionEffect, Rgb};

use super::super::column;
use super::super::gauge::{Gauge, Gauged};
use super::super::sheet::ENTER;

/// Une ligne : son identifiant, son paramètre, et si elle peut écrire.
#[derive(Clone, Copy)]
struct Row<'a> {
    id: Id,
    param: &'a Param,
    open: bool,
}

/// Les réglages de `def` pour l'effet `applied`, sous l'identifiant
/// `id` ; le paramètre et la valeur qu'un geste fini demande.
pub(super) fn rows(
    ui: &mut Ui,
    (id, open): (Id, bool),
    def: &EffectDef,
    applied: &ExtensionEffect,
) -> Option<(EffectToken, EffectValue)> {
    column::grid(ui, id, 2, |ui| {
        let mut asked = None;
        for param in &def.params {
            let row = Row {
                id: id.with(param.name.as_str()),
                param,
                open,
            };
            let value = applied.values.get(&param.name);
            asked = asked.or(self::row(ui, row, value));
        }
        asked.map(|value| (value.0.name.clone(), value.1))
    })
}

/// La ligne de `row`, la valeur `value` du clip lue ou son défaut ; son
/// paramètre et la valeur qu'un geste demande.
fn row<'a>(
    ui: &mut Ui,
    row: Row<'a>,
    value: Option<&EffectValue>,
) -> Option<(&'a Param, EffectValue)> {
    let asked = match (&row.param.shape, value) {
        (
            Shape::Number {
                min, max, default, ..
            },
            value,
        ) => {
            let now = match value {
                Some(EffectValue::Number(now)) => *now,
                _ => *default,
            };
            number(ui, row, (*min, *max, *default), now)
        }
        (Shape::Switch { .. }, Some(EffectValue::Switch(now))) => switch(ui, row, *now),
        (Shape::Switch { default, .. }, _) => switch(ui, row, *default),
        (Shape::Color { .. }, Some(EffectValue::Color(now))) => color(ui, row, *now),
        (Shape::Color { default }, _) => color(ui, row, *default),
        (Shape::Choice { .. }, Some(EffectValue::Choice(now))) => choice(ui, row, now),
        (Shape::Choice { default, .. }, _) => choice(ui, row, default),
    };
    asked.map(|value| (row.param, value))
}

/// Ce que le champ de `row` montre : la saisie gardée tant qu'il a le
/// clavier, `now` sinon ; et la clé où la garder.
fn typed(ui: &Ui, row: Row<'_>, now: String) -> (String, Id) {
    let kept = row.id.with("saisie");
    let typing = ui.memory(|memory| memory.has_focus(row.id));
    let typed = ui
        .data(|data| data.get_temp::<String>(kept))
        .filter(|_| typing)
        .unwrap_or(now);
    (typed, kept)
}

/// Un nombre borné : un curseur avec unité, et son champ tapé gardé dans
/// la mémoire d'egui le temps qu'il a le clavier.
fn number(
    ui: &mut Ui,
    row: Row<'_>,
    (min, max, default): (i32, i32, i32),
    now: i32,
) -> Option<EffectValue> {
    let gauge = Gauge {
        label: &row.param.title,
        id: row.id,
        unit: &row.param.unit,
        range: (min, max),
        neutral: default,
        steps: if max - min > 500 {
            (5.0, 25.0)
        } else {
            (1.0, 5.0)
        },
        open: row.open,
    };
    let (mut typed, kept) = typed(ui, row, now.to_string());
    let face = |shown: i32| shown.to_string();
    let asked = gauge.row(ui, (now, &face), &mut typed);
    ui.data_mut(|data| data.insert_temp(kept, typed.clone()));
    match asked? {
        Gauged::Dragged(value) => Some(EffectValue::Number(value)),
        Gauged::Entered => typed
            .trim()
            .parse::<i32>()
            .ok()
            .map(|value| value.clamp(min, max))
            .filter(|value| *value != now)
            .map(EffectValue::Number),
    }
}

/// Un booléen : une bascule à l'accent quand il est mis.
fn switch(ui: &mut Ui, row: Row<'_>, now: bool) -> Option<EffectValue> {
    column::label(ui, &row.param.title);
    let text = if now { "Activé" } else { "Désactivé" };
    let button = Button::selectable(now, text).min_size([72.0, 18.0].into());
    let clicked = ui.add_enabled(row.open, button).clicked();
    ui.end_row();
    clicked.then_some(EffectValue::Switch(!now))
}

/// Une couleur : son carré, et le champ `#rrggbb` validé d'Entrée.
fn color(ui: &mut Ui, row: Row<'_>, now: Rgb) -> Option<EffectValue> {
    let named = column::label(ui, &row.param.title);
    let typing = ui.memory(|memory| memory.has_focus(row.id));
    let (mut typed, kept) = typed(ui, row, now.to_string());
    let entered = ui
        .horizontal(|ui| {
            let (place, _) = ui.allocate_exact_size([18.0, 18.0].into(), egui::Sense::hover());
            let Rgb { r, g, b } = now;
            ui.painter()
                .rect_filled(place, 3.0, egui::Color32::from_rgb(r, g, b));
            let edit = TextEdit::singleline(&mut typed)
                .id(row.id)
                .return_key(row.open.then_some(ENTER))
                .desired_width(72.0);
            let response = ui
                .add_enabled(row.open || typing, edit)
                .labelled_by(named.id);
            response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter))
        })
        .inner;
    ui.end_row();
    ui.data_mut(|data| data.insert_temp(kept, typed.clone()));
    let parsed = entered.then(|| typed.trim().parse::<Rgb>().ok()).flatten();
    parsed.filter(|color| *color != now).map(EffectValue::Color)
}

/// Un choix : la liste de ses options, à leurs titres.
fn choice(ui: &mut Ui, row: Row<'_>, now: &EffectToken) -> Option<EffectValue> {
    let Shape::Choice { options, .. } = &row.param.shape else {
        return None;
    };
    column::label(ui, &row.param.title);
    let shown = options
        .iter()
        .find(|option| option.id == *now)
        .map_or(now.as_str(), |option| option.title.as_str());
    let asked = ui
        .add_enabled_ui(row.open, |ui| {
            let mut asked = None;
            ComboBox::from_id_salt(row.id)
                .selected_text(shown)
                .show_ui(ui, |ui| {
                    for option in options {
                        let on = option.id == *now;
                        if ui.selectable_label(on, &option.title).clicked() && !on {
                            asked = Some(EffectValue::Choice(option.id.clone()));
                        }
                    }
                });
            asked
        })
        .inner;
    ui.end_row();
    asked
}
