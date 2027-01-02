//! Les réglages typés qu'un manifeste d'extension décrit, partagés par la
//! carte « Effets d'extension » (SV-510, `added/param.rs`) et par la carte
//! « Généré par … » (SV-513, `made/param.rs`) : un nombre borné est un
//! curseur avec unité (`gauge.rs`), un booléen une bascule, une couleur
//! son carré, qui ouvre le sélecteur, et son champ `#rrggbb`, un choix une
//! liste, un texte un champ.
//!
//! **Rien ne part pendant le geste.** Le curseur rend sa valeur au
//! relâchement, un champ à Entrée ou quand il perd le clavier, le
//! sélecteur de couleur quand le bouton de la souris se lève. Chaque
//! réglage rend la valeur qu'un geste fini demande, et seulement si elle
//! diffère de `now` ; l'appelant l'écrit dans sa forme.

use egui::{Button, Id, TextEdit, Ui};

use super::column;
use super::dropdown::Dropdown;
use super::gauge::{Gauge, Gauged};
use super::sheet::ENTER;

/// La largeur d'un champ de couleur, en points : `#rrggbbaa`.
const COLOR_FIELD: f32 = 84.0;

/// Une ligne de réglage : son identifiant, le même d'une image à l'autre,
/// son libellé, et si elle peut écrire.
#[derive(Clone, Copy)]
pub(super) struct Knob<'a> {
    pub(super) id: Id,
    pub(super) label: &'a str,
    pub(super) open: bool,
}

/// Ce qu'un curseur compte, en pas entiers : ses bornes, sa valeur
/// neutre, son unité, ce qu'il montre d'un pas, et comment son champ se
/// lit.
pub(super) struct Scale<'a> {
    pub(super) range: (i32, i32),
    pub(super) neutral: i32,
    pub(super) unit: &'a str,
    pub(super) face: &'a dyn Fn(i32) -> String,
    pub(super) read: &'a dyn Fn(&str) -> Option<i32>,
}

/// Ce que le champ de `knob` montre : la saisie gardée tant qu'il a le
/// clavier, `now` sinon ; et la clé où la garder.
fn typed(ui: &Ui, knob: Knob<'_>, now: String) -> (String, Id) {
    let kept = knob.id.with("saisie");
    let typing = ui.memory(|memory| memory.has_focus(knob.id));
    let typed = ui
        .data(|data| data.get_temp::<String>(kept))
        .filter(|_| typing)
        .unwrap_or(now);
    (typed, kept)
}

/// Un nombre : un curseur avec unité sur `now`, en pas, et son champ tapé
/// gardé dans la mémoire d'egui le temps qu'il a le clavier.
pub(super) fn number(ui: &mut Ui, knob: Knob<'_>, scale: &Scale<'_>, now: i32) -> Option<i32> {
    let (min, max) = scale.range;
    let gauge = Gauge {
        label: knob.label,
        id: knob.id,
        unit: scale.unit,
        range: scale.range,
        neutral: scale.neutral,
        steps: if max - min > 500 {
            (5.0, 25.0)
        } else {
            (1.0, 5.0)
        },
        open: knob.open,
    };
    let (mut typed, kept) = typed(ui, knob, (scale.face)(now));
    let asked = gauge.row(ui, (now, scale.face), &mut typed);
    ui.data_mut(|data| data.insert_temp(kept, typed.clone()));
    match asked? {
        Gauged::Dragged(value) => Some(value),
        Gauged::Entered => (scale.read)(typed.trim())
            .map(|value| value.clamp(min, max))
            .filter(|value| *value != now),
    }
}

/// Un booléen : une bascule à l'accent quand il est mis.
pub(super) fn switch(ui: &mut Ui, knob: Knob<'_>, now: bool) -> Option<bool> {
    column::label(ui, knob.label);
    let text = if now { "Activé" } else { "Désactivé" };
    let button = Button::selectable(now, text).min_size([72.0, 18.0].into());
    let clicked = ui.add_enabled(knob.open, button).clicked();
    ui.end_row();
    clicked.then_some(!now)
}

/// Une couleur `now`, en RVBA non prémultiplié : son carré, qui ouvre le
/// sélecteur, et son champ `#rrggbb`, ou `#rrggbbaa` si `alpha`.
pub(super) fn color(ui: &mut Ui, knob: Knob<'_>, now: [u8; 4], alpha: bool) -> Option<[u8; 4]> {
    let named = column::label(ui, knob.label);
    let typing = ui.memory(|memory| memory.has_focus(knob.id));
    let (mut typed, kept) = typed(ui, knob, hex(now, alpha));
    let asked = ui
        .horizontal(|ui| {
            let picked = picker(ui, knob, now, alpha);
            let edit = TextEdit::singleline(&mut typed)
                .id(knob.id)
                .return_key(knob.open.then_some(ENTER))
                .desired_width(COLOR_FIELD);
            let response = ui
                .add_enabled(knob.open || typing, edit)
                .labelled_by(named.id);
            let entered =
                response.lost_focus() && ui.input(|input| input.key_pressed(egui::Key::Enter));
            picked.or_else(|| entered.then(|| parsed(&typed, alpha)).flatten())
        })
        .inner;
    ui.end_row();
    ui.data_mut(|data| data.insert_temp(kept, typed.clone()));
    asked.filter(|asked| *asked != now)
}

/// Le carré de la couleur, qui ouvre le sélecteur d'egui ; la couleur
/// choisie, une fois le bouton de la souris levé. Ce qu'on y glisse se
/// garde dans la mémoire d'egui jusque-là.
fn picker(ui: &mut Ui, knob: Knob<'_>, now: [u8; 4], alpha: bool) -> Option<[u8; 4]> {
    let held = knob.id.with("sélecteur");
    let mut shown: [u8; 4] = ui.data(|data| data.get_temp(held)).unwrap_or(now);
    let response = ui
        .add_enabled_ui(knob.open, |ui| {
            if alpha {
                ui.color_edit_button_srgba_unmultiplied(&mut shown)
            } else {
                let mut rgb = [shown[0], shown[1], shown[2]];
                let response = ui.color_edit_button_srgb(&mut rgb);
                shown = [rgb[0], rgb[1], rgb[2], u8::MAX];
                response
            }
        })
        .inner;
    response.on_hover_text(format!("Choisir {}", knob.label.to_lowercase()));
    let pressed = ui.input(|input| input.pointer.any_down());
    if shown == now || !pressed {
        ui.data_mut(|data| data.remove::<[u8; 4]>(held));
        return (shown != now).then_some(shown);
    }
    ui.data_mut(|data| data.insert_temp(held, shown));
    None
}

/// `rgba` écrit `#rrggbb`, ou `#rrggbbaa` si `alpha`.
fn hex([r, g, b, a]: [u8; 4], alpha: bool) -> String {
    if alpha {
        format!("#{r:02x}{g:02x}{b:02x}{a:02x}")
    } else {
        format!("#{r:02x}{g:02x}{b:02x}")
    }
}

/// La couleur que `text` écrit, `#rrggbb` ou, si `alpha`, `#rrggbbaa`.
fn parsed(text: &str, alpha: bool) -> Option<[u8; 4]> {
    let digits = text.trim().strip_prefix('#')?;
    let byte = |at: usize| u8::from_str_radix(digits.get(at..at + 2)?, 16).ok();
    let opaque = [byte(0)?, byte(2)?, byte(4)?, u8::MAX];
    match digits.len() {
        6 => Some(opaque),
        8 if alpha => Some([opaque[0], opaque[1], opaque[2], byte(6)?]),
        _ => None,
    }
}

/// Un choix parmi `options`, chacune son identifiant et son titre ; le
/// rang de celle qu'un clic prend, si ce n'est pas `now`.
pub(super) fn choice(
    ui: &mut Ui,
    knob: Knob<'_>,
    options: &[(&str, &str)],
    now: &str,
) -> Option<usize> {
    let named = column::label(ui, knob.label);
    let shown = options
        .iter()
        .find(|(id, _)| *id == now)
        .map_or(now, |(_, title)| *title);
    let list = Dropdown {
        id: knob.id,
        shown,
        label: named.id,
        width: ui.spacing().combo_width,
    };
    let asked = ui
        .add_enabled_ui(knob.open, |ui| {
            list.show(ui, |ui, choices| {
                let mut asked = None;
                for (rank, (id, title)) in options.iter().enumerate() {
                    let on = *id == now;
                    if choices.add(ui, on, title).clicked() && !on {
                        asked = Some(rank);
                    }
                }
                asked
            })
        })
        .inner;
    ui.end_row();
    asked
}

/// Un texte : un champ, qui rend sa saisie à Entrée ou quand il perd le
/// clavier, si elle diffère de `now`.
pub(super) fn text(ui: &mut Ui, knob: Knob<'_>, now: &str) -> Option<String> {
    let named = column::label(ui, knob.label);
    let typing = ui.memory(|memory| memory.has_focus(knob.id));
    let (mut typed, kept) = typed(ui, knob, now.to_owned());
    let edit = TextEdit::singleline(&mut typed)
        .id(knob.id)
        .return_key(knob.open.then_some(ENTER))
        .desired_width(f32::INFINITY);
    let response = ui
        .add_enabled(knob.open || typing, edit)
        .labelled_by(named.id);
    ui.end_row();
    ui.data_mut(|data| data.insert_temp(kept, typed.clone()));
    (response.lost_focus() && typed != now).then_some(typed)
}

#[cfg(test)]
mod tests {
    use super::{hex, parsed};

    #[test]
    fn an_opaque_color_is_read_from_six_digits() {
        assert_eq!(parsed("#e4572e", false), Some([0xe4, 0x57, 0x2e, 0xff]));
    }

    #[test]
    fn an_alpha_is_read_only_where_the_param_admits_one() {
        assert_eq!(parsed("#00000000", true), Some([0, 0, 0, 0]));
        assert_eq!(parsed("#00000000", false), None);
    }

    #[test]
    fn a_color_is_written_in_lowercase_with_its_alpha() {
        assert_eq!(hex([0x3d, 0x8b, 0xfd, 0x80], true), "#3d8bfd80");
        assert_eq!(hex([0x3d, 0x8b, 0xfd, 0x80], false), "#3d8bfd");
    }
}
