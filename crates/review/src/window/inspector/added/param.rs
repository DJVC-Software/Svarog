//! Les réglages d'un effet d'extension (SV-510), un par paramètre de son
//! manifeste, dessinés par les réglages typés que la carte « Généré par … »
//! partage (`control.rs`). Une valeur absente du clip se montre à son
//! défaut.

use egui::{Id, Ui};
use svarog_render::{EffectDef, Param, Shape};
use svarog_timeline::{EffectToken, EffectValue, ExtensionEffect, Rgb};

use super::super::column;
use super::super::control::{self, Knob, Scale};

/// Une ligne : son identifiant, son paramètre, et si elle peut écrire.
#[derive(Clone, Copy)]
struct Row<'a> {
    id: Id,
    param: &'a Param,
    open: bool,
}

impl Row<'_> {
    /// La ligne vue des réglages typés.
    fn knob(&self) -> Knob<'_> {
        Knob {
            id: self.id,
            label: &self.param.title,
            open: self.open,
        }
    }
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
    let knob = row.knob();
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
        (Shape::Switch { .. }, Some(EffectValue::Switch(now))) => switched(ui, knob, *now),
        (Shape::Switch { default, .. }, _) => switched(ui, knob, *default),
        (Shape::Color { .. }, Some(EffectValue::Color(now))) => color(ui, knob, *now),
        (Shape::Color { default }, _) => color(ui, knob, *default),
        (Shape::Choice { .. } | Shape::File { .. }, Some(EffectValue::Choice(now))) => {
            choice(ui, row, now)
        }
        (Shape::Choice { default, .. } | Shape::File { default, .. }, _) => {
            choice(ui, row, default)
        }
    };
    asked.map(|value| (row.param, value))
}

/// Un nombre borné, en entiers : un curseur avec unité.
fn number(
    ui: &mut Ui,
    row: Row<'_>,
    (min, max, default): (i32, i32, i32),
    now: i32,
) -> Option<EffectValue> {
    let face = |shown: i32| shown.to_string();
    let read = |text: &str| text.parse::<i32>().ok();
    let scale = Scale {
        range: (min, max),
        neutral: default,
        unit: &row.param.unit,
        face: &face,
        read: &read,
    };
    control::number(ui, row.knob(), &scale, now).map(EffectValue::Number)
}

/// Un booléen : une bascule.
fn switched(ui: &mut Ui, knob: Knob<'_>, now: bool) -> Option<EffectValue> {
    control::switch(ui, knob, now).map(EffectValue::Switch)
}

/// Une couleur opaque.
fn color(ui: &mut Ui, knob: Knob<'_>, now: Rgb) -> Option<EffectValue> {
    let Rgb { r, g, b } = now;
    let [r, g, b, _] = control::color(ui, knob, [r, g, b, u8::MAX], false)?;
    Some(EffectValue::Color(Rgb { r, g, b }))
}

/// Un choix, ou un fichier du paquet (SV-541) : la liste de ses options,
/// à leurs titres.
fn choice(ui: &mut Ui, row: Row<'_>, now: &EffectToken) -> Option<EffectValue> {
    let listed: Vec<(&EffectToken, &str)> = match &row.param.shape {
        Shape::Choice { options, .. } => options
            .iter()
            .map(|option| (&option.id, option.title.as_str()))
            .collect(),
        Shape::File { options, .. } => options
            .iter()
            .map(|file| (&file.id, file.title.as_str()))
            .collect(),
        _ => return None,
    };
    let shown: Vec<(&str, &str)> = listed
        .iter()
        .map(|(id, title)| (id.as_str(), *title))
        .collect();
    let rank = control::choice(ui, row.knob(), &shown, now.as_str())?;
    listed
        .get(rank)
        .map(|(id, _)| EffectValue::Choice((*id).clone()))
}
