//! L'inspecteur de la transition choisie (SV-444) : sa piste et sa coupe,
//! sa forme, sa durée, et son retrait, comme la transition choisie sur la
//! timeline de Premiere ou de Resolve.
//!
//! **Chaque changement est un seul `set_transition`** : la forme garde la
//! durée, la durée tapée garde la forme (`domain/edit/shape.rs`). La durée
//! est un curseur avec unité (SV-482, `gauge.rs`) : il compte en paires de
//! trames, un fondu durant toujours un nombre pair de trames, jusqu'à
//! cinq secondes, et son double-clic rend la demi-seconde par défaut. Son
//! champ se tape en secondes, à la virgule ou au point, et part à Entrée ;
//! tant qu'il n'a pas le clavier, il montre la durée que la scène a lue.
//! Sur une piste verrouillée, tout se montre sans se changer.

use egui::{Button, Id, Ui};
use svarog_timeline::{Timecode, TransitionKind};

use super::super::shapes::name;
use super::column;
use super::dropdown::Dropdown;
use super::fold::fold;
use super::gauge::{self, Gauge, Gauged};
use super::{head, track};
use crate::domain::{Edit, Fade, Lane, Scene, read_seconds, shown_seconds};

/// Le libellé du champ de la durée.
const DURATION: &str = "Durée (s)";

/// La transition que l'inspecteur montre.
pub(super) struct Shaped<'a> {
    pub(super) scene: &'a Scene,
    pub(super) lane: &'a Lane,
    pub(super) fade: &'a Fade,
    /// Vrai si une écriture peut partir : aucun appel en vol, aucun geste
    /// tenu.
    pub(super) free: bool,
}

/// L'inspecteur de `shaped`, et l'écriture qu'un choix demande.
pub(super) fn show(ui: &mut Ui, shaped: &Shaped<'_>) -> Option<Edit> {
    let under = format!("{} · coupe à {}", track(shaped.lane), shaped.fade.at);
    head::show(ui, name(shaped.fade.kind), &under);
    let open = shaped.free && !shaped.lane.locked;
    fold(ui, "Transition", |ui| {
        let changed = column::grid(ui, "inspecteur-transition", 2, |ui| {
            column::field(ui, "Début", &shaped.fade.footprint.start().to_string());
            column::field(ui, "Fin", &shaped.fade.footprint.end().to_string());
            let formed = form(ui, shaped, open);
            let timed = timed(ui, shaped, open);
            formed.or(timed)
        });
        let removed = ui.add_enabled(open, Button::new("Retirer la transition"));
        let removed = removed
            .clicked()
            .then(|| Edit::unshape(shaped.scene, &shaped.lane.track_id, shaped.fade.at))
            .flatten();
        changed.or(removed)
    })
}

/// La liste des formes ; l'écriture de celle qu'on vient de choisir.
fn form(ui: &mut Ui, shaped: &Shaped<'_>, open: bool) -> Option<Edit> {
    let named = column::label(ui, "Forme");
    let current = shaped.fade.kind;
    let list = Dropdown {
        id: Id::new("forme de la transition"),
        shown: name(current),
        label: named.id,
        width: ui.spacing().combo_width,
    };
    let chosen = ui
        .add_enabled_ui(open, |ui| {
            list.show(ui, |ui, choices| {
                let mut chosen = None;
                for kind in TransitionKind::ALL {
                    if choices.add(ui, kind == current, name(kind)).clicked() {
                        chosen = Some(kind);
                    }
                }
                chosen
            })
        })
        .inner;
    ui.end_row();
    let (track, at) = (&shaped.lane.track_id, shaped.fade.at);
    chosen.and_then(|kind| Edit::shape(shaped.scene, track, at, kind))
}

/// Le curseur de la durée ; l'écriture de la durée lâchée, ou validée par
/// Entrée.
fn timed(ui: &mut Ui, shaped: &Shaped<'_>, open: bool) -> Option<Edit> {
    let (track, at) = (&shaped.lane.track_id, shaped.fade.at);
    let rate = shaped.scene.frame_rate();
    let id = Id::new(("transition", track, at, DURATION));
    let typing = ui.memory(|memory| memory.has_focus(id));
    let duration = shaped.fade.footprint.duration();
    let mut typed = typing
        .then(|| ui.data(|data| data.get_temp::<String>(id)))
        .flatten()
        .unwrap_or_else(|| shown_seconds(duration));
    let gauge = Gauge {
        label: DURATION,
        id,
        unit: "s",
        range: (1, gauge::reach(Timecode::new(5, 2).ok()?, rate)),
        neutral: gauge::reach(Timecode::new(1, 4).ok()?, rate),
        steps: (0.25, 1.0),
        open,
    };
    let face = |pairs: i32| gauge::seconds(pairs.saturating_mul(2), rate);
    let pairs = gauge::frames(duration, rate) / 2;
    let asked = gauge.row(ui, (pairs, &face), &mut typed);
    ui.data_mut(|data| data.insert_temp(id, typed.clone()));
    let duration = match asked? {
        Gauged::Entered => read_seconds(&typed)?,
        Gauged::Dragged(pairs) => gauge::span(pairs.saturating_mul(2), rate)?,
    };
    Edit::stretch(shaped.scene, track, at, duration)
}
