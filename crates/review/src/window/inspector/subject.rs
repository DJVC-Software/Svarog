//! « Suivre le sujet » et le punch-in (SV-502), sous les réglages de la
//! carte Transformation : le fichier de suivi de SV-486, choisi par
//! `Parcourir…` (SV-376) ou tapé, le zoom et le lissage, puis la réplique
//! d'un punch-in et son zoom (`subject/punch.rs`). « Suivre le sujet »
//! les envoie en un seul `set_clip { transform: { follow } }` (SV-487,
//! `domain/edit/subject.rs`), et la carte dit ce que le serveur a posé
//! (`subject/report.rs`).
//!
//! **Les réglages restent à la fenêtre jusqu'au clic** : rien ne part
//! pendant qu'on les glisse, et ils se gardent tant que le même clip est
//! montré ; un autre clip les remet à ceux du serveur par défaut (zoom
//! 100 %, lissage d'un tiers de seconde, punch-in à 130 %).

mod punch;
mod report;

use std::mem;
use std::path::PathBuf;

use egui::{Button, Id, RichText, TextEdit, Ui};
use svarog_timeline::{FrameRate, Timecode};

use super::super::Ask;
use super::clip::Clip;
use super::column;
use super::gauge::{self, Gauge, Gauged};
use crate::domain::{Edit, ItemId, PunchIn, Tracking, read_seconds, shown_seconds};
use crate::picker::{Pick, Picker};

#[cfg(all(test, unix))]
pub(in crate::window) use report::{KEYS, OUTSIDE};

/// Le libellé du fichier de suivi.
pub(in crate::window) const FILE: &str = "Fichier de suivi";
/// Le libellé du zoom du suivi.
const ZOOM: &str = "Zoom";
/// Le libellé du lissage.
const SMOOTHING: &str = "Lissage";
/// Le bouton qui envoie le suivi.
pub(in crate::window) const FOLLOW: &str = "Suivre le sujet";
/// Les bornes du zoom du suivi, en pour cent, que le serveur publie.
const ZOOMS: (i32, i32) = (100, 400);
/// La place du bouton `Parcourir…` à côté du champ, l'écart compris, en
/// points : le bouton s'arrête ainsi avant la marge de la carte.
const BROWSE: f32 = 100.0;

/// Ce qu'un curseur montre d'une valeur.
type Face<'a> = &'a dyn Fn(i32) -> String;
/// Comment le champ d'un curseur se lit.
type Read<'a> = &'a dyn Fn(&str) -> Option<i32>;

/// Les réglages du suivi d'un clip, gardés d'une image à l'autre, et le
/// sélecteur de son fichier.
#[derive(Debug, Default)]
pub(super) struct Tracker {
    picker: Picker<()>,
    /// Le clip dont les réglages sont tenus.
    clip: Option<ItemId>,
    file: String,
    /// Le zoom, en pour cent.
    zoom: i32,
    /// Le lissage, en trames de la timeline.
    smoothing: i32,
    /// Le numéro de la réplique du punch-in, depuis 1.
    cue: Option<u32>,
    /// Le zoom du punch-in, en pour cent.
    punch: i32,
    /// Vrai une fois « Suivre le sujet » cliqué sur ce clip : un refus du
    /// suivi se dit alors dans la carte.
    asked: bool,
}

impl Tracker {
    /// Le sélecteur du fichier remplacé par `program`, qu'une épreuve fait
    /// répondre à la place de zenity.
    #[cfg(all(test, unix))]
    pub(super) fn picking_with(&mut self, program: PathBuf) {
        self.picker = Picker::new(program);
    }

    /// Les réglages du clip `clip`, remis à ceux du serveur par défaut
    /// s'ils tenaient un autre clip.
    fn hold(&mut self, clip: &ItemId, rate: FrameRate) {
        if self.clip.as_ref() == Some(clip) {
            return;
        }
        *self = Self {
            picker: mem::take(&mut self.picker),
            clip: Some(clip.clone()),
            file: String::new(),
            zoom: ZOOMS.0,
            smoothing: third(rate),
            cue: None,
            punch: punch::PUNCH_ZOOM,
            asked: false,
        };
    }
}

/// Le suivi du sujet de `clip` sous les réglages de sa carte, ses
/// réglages tenus par `tracker` ; l'écriture que « Suivre le sujet »
/// demande.
pub(super) fn rows(ui: &mut Ui, clip: &Clip<'_>, tracker: &mut Tracker) -> Option<Ask> {
    let id = &clip.block.id;
    tracker.hold(id, clip.scene.frame_rate());
    if let Some(((), path)) = tracker.picker.take() {
        tracker.file = path.display().to_string();
    }
    let open = clip.free && !clip.lane.locked;
    heading(ui, "Suivi du sujet");
    column::grid(ui, ("suivi", id), 2, |ui| {
        file(ui, tracker, open);
        settings(ui, clip, tracker, open);
    });
    heading(ui, "Punch-in");
    column::grid(ui, ("punch-in", id), 2, |ui| {
        punch::rows(ui, clip, tracker, open);
    });
    ui.add_space(4.0);
    let asked = follow(ui, clip, tracker, open);
    report::show(ui, clip, tracker.asked);
    asked
}

/// Le titre d'une partie de la carte.
fn heading(ui: &mut Ui, text: &str) {
    ui.add_space(8.0);
    ui.label(RichText::new(text).strong());
    ui.add_space(2.0);
}

/// La ligne du fichier : le chemin tapé ou choisi, et `Parcourir…`.
fn file(ui: &mut Ui, tracker: &mut Tracker, open: bool) {
    let named = column::label(ui, FILE);
    ui.horizontal(|ui| {
        let width = (ui.available_width() - BROWSE).max(48.0);
        let edit = TextEdit::singleline(&mut tracker.file)
            .hint_text("suivi.json")
            .desired_width(width);
        ui.add_enabled(open, edit).labelled_by(named.id);
        let free = open && !tracker.picker.open();
        let browse = ui
            .add_enabled(free, Button::new("Parcourir…"))
            .on_hover_text("Choisir le fichier de suivi du sujet");
        if browse.clicked() {
            tracker.picker.ask((), Pick::Track, ui.ctx());
        }
    });
    ui.end_row();
}

/// Les lignes du zoom et du lissage.
fn settings(ui: &mut Ui, clip: &Clip<'_>, tracker: &mut Tracker, open: bool) {
    let (id, rate) = (&clip.block.id, clip.scene.frame_rate());
    let zoom = Gauge {
        label: ZOOM,
        id: Id::new(("suivi", id, ZOOM)),
        unit: "%",
        range: ZOOMS,
        neutral: ZOOMS.0,
        steps: (1.0, 5.0),
        open,
    };
    let percent = |value: i32| format!("{value} %");
    let read = |text: &str| text.parse::<i32>().ok();
    let held = (tracker.zoom, &percent as Face<'_>);
    if let Some(value) = gauged(ui, &zoom, held, (tracker.zoom.to_string(), &read)) {
        tracker.zoom = value.clamp(ZOOMS.0, ZOOMS.1);
    }
    let longest = Timecode::new(5, 1).map_or(1, |most| gauge::reach(most, rate));
    let smoothing = Gauge {
        label: SMOOTHING,
        id: Id::new(("suivi", id, SMOOTHING)),
        unit: "s",
        range: (0, longest),
        neutral: third(rate),
        steps: (0.5, 1.0),
        open,
    };
    let seconds = |frames: i32| gauge::seconds(frames, rate);
    let typed = gauge::span(tracker.smoothing, rate).map_or_else(String::new, shown_seconds);
    let read = |text: &str| read_seconds(text).map(|time| gauge::frames(time, rate));
    let held = (tracker.smoothing, &seconds as Face<'_>);
    if let Some(frames) = gauged(ui, &smoothing, held, (typed, &read)) {
        tracker.smoothing = frames.clamp(0, longest);
    }
}

/// « Suivre le sujet », grisé sans fichier ; l'écriture que son clic
/// demande.
fn follow(ui: &mut Ui, clip: &Clip<'_>, tracker: &mut Tracker, open: bool) -> Option<Ask> {
    let file = tracker.file.trim();
    let why = if open {
        "Choisis d'abord un fichier de suivi"
    } else {
        "Une écriture est en cours, ou la piste est verrouillée"
    };
    let clicked = ui
        .add_enabled(open && !file.is_empty(), Button::new(FOLLOW))
        .on_hover_text("Le serveur pose les images clés de la position et de l'échelle")
        .on_disabled_hover_text(why)
        .clicked();
    if !clicked {
        return None;
    }
    let rate = clip.scene.frame_rate();
    let punch_in = tracker
        .cue
        .zip(clip.subtitles)
        .map(|(cue, subtitles)| PunchIn {
            cue,
            zoom: u16::try_from(tracker.punch).unwrap_or(130),
            language: subtitles.language().to_owned(),
        });
    let tracking = Tracking {
        file: PathBuf::from(file),
        zoom: u16::try_from(tracker.zoom).ok()?,
        smoothing: gauge::span(tracker.smoothing, rate)?,
        punch_in,
    };
    tracker.asked = true;
    Edit::follow(clip.scene, &clip.block.id, tracking).map(Ask::Write)
}

/// La ligne du curseur `gauge` sur la valeur que `held` montre, son champ
/// écrit `typed` hors de la saisie et lu par `read` ; la valeur que son
/// geste fini demande, encore à borner.
fn gauged(
    ui: &mut Ui,
    gauge: &Gauge<'_>,
    held: (i32, Face<'_>),
    (typed, read): (String, Read<'_>),
) -> Option<i32> {
    let memory = gauge.id.with("tapé");
    let typing = ui.memory(|memory| memory.has_focus(gauge.id));
    let mut text = ui
        .data(|data| data.get_temp::<String>(memory))
        .filter(|_| typing)
        .unwrap_or(typed);
    let asked = gauge.row(ui, held, &mut text);
    ui.data_mut(|data| data.insert_temp(memory, text.clone()));
    match asked? {
        Gauged::Dragged(value) => Some(value),
        Gauged::Entered => read(text.trim()),
    }
}

/// Le lissage que le serveur prend par défaut, un tiers de seconde, en
/// trames de `rate`.
fn third(rate: FrameRate) -> i32 {
    Timecode::new(1, 3).map_or(0, |third| gauge::frames(third, rate))
}
