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
//!
//! **Les formes des extensions suivent celles du cœur, sous leur paquet**
//! (SV-552). Celle d'un paquet absent se dit manquante, et rendue en fondu
//! enchaîné : elle reste au projet, et revient avec son paquet.

use egui::{Button, Id, RichText, Ui};
use svarog_timeline::{Timecode, TransitionKind};

use super::super::shapes::titled;
use super::super::style::{MUTED, TOLD};
use super::column;
use super::dropdown::{Choices, Dropdown};
use super::fold::fold;
use super::gauge::{self, Gauge, Gauged};
use super::{head, track};
use crate::domain::{Edit, Fade, Lane, Scene, read_seconds, shown_seconds};
use crate::extension::Offers;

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
    /// Les transitions des extensions actives.
    pub(super) offers: &'a Offers,
}

/// Ce que l'inspecteur dit d'une transition dont le paquet manque.
const MISSING: &str = "Paquet absent : rendue en fondu enchaîné";
/// La taille d'un intertitre de paquet, celle de la liste « Ajouter un
/// effet ».
const OWNER: f32 = 11.0;

/// L'inspecteur de `shaped`, et l'écriture qu'un choix demande.
pub(super) fn show(ui: &mut Ui, shaped: &Shaped<'_>) -> Option<Edit> {
    let under = format!("{} · coupe à {}", track(shaped.lane), shaped.fade.at);
    head::show(ui, &titled(&shaped.fade.kind, shaped.offers), &under);
    if let TransitionKind::Extension(placed) = &shaped.fade.kind
        && shaped.offers.passage(placed).is_none()
    {
        ui.label(RichText::new(MISSING).color(TOLD));
    }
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
    let current = &shaped.fade.kind;
    let shown = titled(current, shaped.offers);
    let list = Dropdown {
        id: Id::new("forme de la transition"),
        shown: &shown,
        label: named.id,
        width: ui.spacing().combo_width,
    };
    let chosen = ui
        .add_enabled_ui(open, |ui| {
            list.show(ui, |ui, choices| {
                entries(ui, choices, shaped.offers, current)
            })
        })
        .inner;
    ui.end_row();
    let (track, at) = (&shaped.lane.track_id, shaped.fade.at);
    chosen.and_then(|kind| Edit::shape(shaped.scene, track, at, kind))
}

/// Les choix de la liste, un intertitre à chaque paquet, celui de
/// `current` allumé ; la forme cliquée.
fn entries(
    ui: &mut Ui,
    choices: &mut Choices,
    offers: &Offers,
    current: &TransitionKind,
) -> Option<TransitionKind> {
    let mut chosen = None;
    let mut owner = None;
    for kind in kinds(offers) {
        if let Some(heading) = heading(offers, &kind, &mut owner) {
            ui.separator();
            ui.label(RichText::new(heading).size(OWNER).color(MUTED));
        }
        let (said, on) = (titled(&kind, offers), kind == *current);
        // Le nom entier pour un lecteur d'écran, qui n'a pas vu
        // l'intertitre, comme dans la liste « Ajouter un effet ».
        let response = match owner.filter(|_| matches!(kind, TransitionKind::Extension(_))) {
            Some(title) => choices.add_named(ui, on, (&said, &format!("{said} · {title}"))),
            None => choices.add(ui, on, &said),
        };
        if response.clicked() {
            chosen = Some(kind);
        }
    }
    chosen
}

/// Les formes que la liste propose : celles du cœur, puis celles des
/// extensions actives, dans l'ordre de leurs paquets.
fn kinds(offers: &Offers) -> impl Iterator<Item = TransitionKind> + '_ {
    let added = offers
        .passages()
        .iter()
        .map(|offer| TransitionKind::Extension(offer.placed()));
    TransitionKind::ALL.into_iter().chain(added)
}

/// L'intertitre à poser avant `kind`, s'il ouvre un paquet ; `owner` est
/// celui du paquet ouvert.
fn heading<'a>(
    offers: &'a Offers,
    kind: &TransitionKind,
    owner: &mut Option<&'a str>,
) -> Option<&'a str> {
    let TransitionKind::Extension(placed) = kind else {
        return None;
    };
    let title = offers.passage(placed)?.owner.as_str();
    (*owner != Some(title)).then(|| {
        *owner = Some(title);
        title
    })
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
