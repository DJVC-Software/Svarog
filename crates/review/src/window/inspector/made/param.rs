//! Les réglages d'une recette (SV-513), un par paramètre du générateur,
//! dessinés par les réglages typés que la carte « Effets d'extension »
//! partage (`control.rs`). Une valeur que la recette ne porte pas se
//! montre au défaut du manifeste.
//!
//! **Un nombre se glisse par pas entiers** (`gauge.rs`) : celui du
//! manifeste s'il en donne un, sinon l'unité d'une plage entière d'au
//! moins dix, sinon le centième de la plage. Ce qui part est la valeur
//! au pas, écrite entière quand elle l'est : le serveur range un nombre
//! entier sans décimale, et la carte compare sa valeur à la sienne.
//!
//! **Un fichier se choisit par `Parcourir…`** ou se tape, chemin absolu
//! ou relatif au dossier du projet ; son extension, et la racine où il
//! tombe, le serveur les juge, et il garde relatif un fichier rangé sous
//! ce dossier (SV-518) : le champ le montre alors ainsi.

use egui::{Button, Id, TextEdit, Ui};
use serde_json::Value;
use svarog_media::generated::{Param, ParamKind};

use super::super::column;
use super::super::control::{self, Knob, Scale};

/// Ce que le champ d'un fichier montre sans chemin.
const NO_FILE: &str = "/chemin/du/fichier";
/// La place du bouton `Parcourir…` à côté du champ, en points.
const BROWSE: f32 = 100.0;

/// Ce qu'une ligne demande.
pub(super) enum Asked {
    /// Cette valeur pour le paramètre.
    Value(Value),
    /// Le sélecteur de fichiers, pour lui.
    Browse,
}

/// La ligne du paramètre `param` à la valeur `now`, sous `id` ; ce
/// qu'un geste fini demande.
pub(super) fn row(
    ui: &mut Ui,
    (id, open): (Id, bool),
    param: &Param,
    now: &Value,
) -> Option<Asked> {
    let knob = Knob {
        id: id.with(param.name.as_str()),
        label: &param.title,
        open,
    };
    let value = match &param.kind {
        ParamKind::Number { min, max, step } => {
            let grid = Grid::of(*min, *max, *step);
            number(ui, knob, grid, (&param.default, now))
        }
        ParamKind::Bool => {
            control::switch(ui, knob, now.as_bool().unwrap_or(false)).map(Value::Bool)
        }
        ParamKind::Color => color(ui, knob, now),
        ParamKind::Text { .. } => {
            control::text(ui, knob, now.as_str().unwrap_or_default()).map(Value::from)
        }
        ParamKind::Choice { choices } => choice(ui, knob, choices, now),
        ParamKind::File { .. } => return file(ui, knob, now),
    };
    value.map(Asked::Value)
}

/// La grille d'un nombre : le pas, et le rang le plus haut.
#[derive(Clone, Copy, Debug, PartialEq)]
struct Grid {
    min: f64,
    unit: f64,
    top: i32,
}

impl Grid {
    /// La grille de `min` à `max`, au pas `step` s'il y en a un.
    fn of(min: f64, max: f64, step: Option<f64>) -> Self {
        let span = max - min;
        let whole = min.fract() == 0.0 && max.fract() == 0.0 && span >= 10.0;
        let unit = step.unwrap_or(if whole { 1.0 } else { span / 100.0 });
        #[expect(
            clippy::cast_possible_truncation,
            reason = "un manifeste borne ses nombres ; au-delà, le curseur s'arrête à i32"
        )]
        let top = (span / unit).floor().min(f64::from(i32::MAX)) as i32;
        Self { min, unit, top }
    }

    /// Le rang de `value`, au pas le plus proche.
    fn rank(self, value: f64) -> i32 {
        #[expect(clippy::cast_possible_truncation, reason = "borné à la grille")]
        let rank = ((value - self.min) / self.unit).round() as i32;
        rank.clamp(0, self.top)
    }

    /// La valeur du rang `rank`, entière quand elle tombe juste.
    fn value(self, rank: i32) -> Value {
        let value = self.min + f64::from(rank) * self.unit;
        let rounded = (value * 1e6).round() / 1e6;
        if rounded.fract() == 0.0 && rounded.abs() < 9e15 {
            #[expect(clippy::cast_possible_truncation, reason = "entier, borné juste avant")]
            return Value::from(rounded as i64);
        }
        Value::from(rounded)
    }

    /// Ce que le curseur montre du rang `rank`, virgule décimale.
    fn face(self, rank: i32) -> String {
        match self.value(rank) {
            Value::Number(number) => number.to_string().replace('.', ","),
            _ => String::new(),
        }
    }
}

/// Un nombre : un curseur sur la grille du paramètre, double-clic à son
/// défaut.
fn number(
    ui: &mut Ui,
    knob: Knob<'_>,
    grid: Grid,
    (default, now): (&Value, &Value),
) -> Option<Value> {
    let face = |rank: i32| grid.face(rank);
    let read = |text: &str| {
        let typed = text.replace(',', ".").parse::<f64>().ok()?;
        Some(grid.rank(typed))
    };
    let scale = Scale {
        range: (0, grid.top),
        neutral: grid.rank(default.as_f64().unwrap_or(grid.min)),
        unit: "",
        face: &face,
        read: &read,
    };
    let rank = grid.rank(now.as_f64().unwrap_or(grid.min));
    control::number(ui, knob, &scale, rank).map(|rank| grid.value(rank))
}

/// Une couleur, `#rrggbbaa` comme le serveur la range.
fn color(ui: &mut Ui, knob: Knob<'_>, now: &Value) -> Option<Value> {
    let now = rgba(now.as_str().unwrap_or("#000000ff"));
    let [r, g, b, a] = control::color(ui, knob, now, true)?;
    Some(Value::from(format!("#{r:02x}{g:02x}{b:02x}{a:02x}")))
}

/// La couleur que `text` écrit, `#rrggbb` ou `#rrggbbaa` ; noire sinon.
fn rgba(text: &str) -> [u8; 4] {
    let digits = text.trim_start_matches('#');
    let byte = |at: usize| {
        digits
            .get(at..at + 2)
            .and_then(|two| u8::from_str_radix(two, 16).ok())
    };
    [byte(0), byte(2), byte(4)]
        .into_iter()
        .collect::<Option<Vec<u8>>>()
        .map_or([0, 0, 0, u8::MAX], |rgb| {
            [rgb[0], rgb[1], rgb[2], byte(6).unwrap_or(u8::MAX)]
        })
}

/// Un choix parmi `choices`, chacun son propre titre.
fn choice(ui: &mut Ui, knob: Knob<'_>, choices: &[String], now: &Value) -> Option<Value> {
    let listed: Vec<(&str, &str)> = choices
        .iter()
        .map(|one| (one.as_str(), one.as_str()))
        .collect();
    let rank = control::choice(ui, knob, &listed, now.as_str().unwrap_or_default())?;
    choices.get(rank).map(|one| Value::from(one.as_str()))
}

/// Un fichier : son chemin tapé, et `Parcourir…`.
fn file(ui: &mut Ui, knob: Knob<'_>, now: &Value) -> Option<Asked> {
    let named = column::label(ui, knob.label);
    let path = now.as_str().unwrap_or_default();
    let asked = ui
        .horizontal(|ui| {
            let kept = knob.id.with("chemin");
            let typing = ui.memory(|memory| memory.has_focus(knob.id));
            let mut typed = ui
                .data(|data| data.get_temp::<String>(kept))
                .filter(|_| typing)
                .unwrap_or_else(|| path.to_owned());
            let width = (ui.available_width() - BROWSE).max(48.0);
            let edit = TextEdit::singleline(&mut typed)
                .id(knob.id)
                .hint_text(NO_FILE)
                .desired_width(width);
            let response = ui
                .add_enabled(knob.open || typing, edit)
                .labelled_by(named.id);
            ui.data_mut(|data| data.insert_temp(kept, typed.clone()));
            let browse = ui.add_enabled(knob.open, Button::new("Parcourir…"));
            let browse = browse.on_hover_text(format!("Choisir {}", knob.label.to_lowercase()));
            if browse.clicked() {
                return Some(Asked::Browse);
            }
            (response.lost_focus() && !typed.is_empty() && typed != path)
                .then(|| Asked::Value(Value::from(typed)))
        })
        .inner;
    ui.end_row();
    asked
}

#[cfg(test)]
mod tests {
    use serde_json::json;

    use super::{Grid, rgba};

    #[test]
    fn a_whole_range_slides_by_units_and_sends_integers() {
        let grid = Grid::of(0.0, 100.0, None);
        assert_eq!(grid.top, 100);
        assert_eq!(grid.value(grid.rank(42.4)), json!(42));
    }

    #[test]
    fn a_stepped_range_slides_by_its_step() {
        let grid = Grid::of(0.5, 3.0, Some(0.25));
        assert_eq!(grid.top, 10);
        assert_eq!(grid.value(3), json!(1.25));
        assert_eq!(grid.face(3), "1,25");
    }

    #[test]
    fn a_narrow_range_without_step_slides_by_hundredths() {
        let grid = Grid::of(0.0, 1.0, None);
        assert_eq!(grid.value(37), json!(0.37));
    }

    #[test]
    fn a_color_without_alpha_is_read_opaque() {
        assert_eq!(rgba("#e4572e"), [0xe4, 0x57, 0x2e, 0xff]);
        assert_eq!(rgba("#00000000"), [0, 0, 0, 0]);
    }
}
