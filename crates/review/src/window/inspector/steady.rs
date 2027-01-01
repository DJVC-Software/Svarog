//! La carte « Stabilisation » de l'inspecteur d'un clip vidéo (SV-522) :
//! la case qui stabilise le clip, la force de l'analyse, le lissage, les
//! bords et le zoom automatique, puis où en est l'analyse de son média
//! (`steady/state.rs`).
//!
//! **Chaque geste part en un seul `set_clip`**, le réglage entier : la
//! case au clic, un curseur au relâchement ou à Entrée, un choix au clic.
//! Changer la force relance l'analyse, qui en dépend ; le lissage, les
//! bords et le zoom ne se lisent qu'au rendu, et l'analyse faite sert.
//!
//! **Tant que l'analyse n'est pas finie, le clip se lit tel quel**, et la
//! carte le dit : le serveur ne rend stabilisé que ce qu'il a analysé.

mod state;

use egui::{Checkbox, Id, Ui};
use svarog_timeline::{Edges, Level, Stabilization, TrackKind};

use super::clip::Clip;
use super::column;
use super::control::{self, Knob, Scale};
use super::fold::fold;
use crate::domain::{Analysis, Edit};

/// Le titre de la carte.
pub(super) const TITLE: &str = "Stabilisation";
/// Le libellé de la case.
pub(super) const ENABLE: &str = "Stabiliser le clip";
/// Le libellé de la force de l'analyse.
pub(super) const SHAKINESS: &str = "Force";
/// Le libellé du lissage.
pub(super) const SMOOTHING: &str = "Lissage";
/// Le libellé des bords découverts.
const EDGES: &str = "Bords";
/// Le libellé du zoom automatique.
const ZOOM: &str = "Zoom auto";
/// Les bords, comme le serveur les nomme, et leur titre.
const EDGE_CHOICES: [(&str, &str); 2] = [("black", "Noirs"), ("keep", "Image précédente")];

/// Ce qu'un geste sur la carte demande.
enum Gesture {
    /// La stabilisation réglée ainsi.
    Set(Stabilization),
    /// L'analyse en cours arrêtée.
    Cancel,
}

/// La carte du clip `clip`, sur une piste vidéo ; l'écriture qu'un geste
/// demande.
pub(super) fn card(ui: &mut Ui, clip: &Clip<'_>) -> Option<Edit> {
    if clip.lane.kind != TrackKind::Video {
        return None;
    }
    let (block, open) = (clip.block, clip.free && !clip.lane.locked);
    let now = block.stabilization;
    let gesture = fold(ui, TITLE, |ui| {
        let mut on = now.enabled;
        let checked = ui
            .add_enabled(open, Checkbox::new(&mut on, ENABLE))
            .changed();
        if checked {
            return Some(Gesture::Set(Stabilization { enabled: on, ..now }));
        }
        if !now.enabled {
            return None;
        }
        let id = Id::new(("stabilisation", &block.id));
        let tuned = column::grid(ui, id, 2, |ui| rows(ui, (id, open), now));
        let cancelled = state::show(ui, analysis(clip, now), open).then_some(Gesture::Cancel);
        tuned.map(Gesture::Set).or(cancelled)
    });
    match gesture? {
        Gesture::Set(steady) => Edit::stabilization(clip.scene, &block.id, steady),
        Gesture::Cancel => Edit::steady_cancel(clip.scene, &block.id),
    }
}

/// L'analyse que le catalogue dit pour le média du clip, à sa force.
fn analysis<'a>(clip: &Clip<'a>, now: Stabilization) -> Option<&'a Analysis> {
    let media = clip.block.media.as_deref()?;
    let medium = clip.scene.facts().media.iter().find(|m| m.id == media)?;
    let force = now.shakiness.value();
    medium.steadying.iter().find(|one| one.shakiness == force)
}

/// La force, le lissage, les bords et le zoom de `now` ; le réglage qu'un
/// geste fini demande.
fn rows(ui: &mut Ui, (id, open): (Id, bool), now: Stabilization) -> Option<Stabilization> {
    let face = |value: i32| value.to_string();
    let read = |text: &str| text.parse::<i32>().ok();
    let knob = |label| Knob {
        id: id.with(label),
        label,
        open,
    };
    let force = Scale {
        range: (1, 10),
        neutral: 5,
        unit: "",
        face: &face,
        read: &read,
    };
    let shaken = control::number(ui, knob(SHAKINESS), &force, now.shakiness.value())
        .and_then(|value| Level::new(value).ok())
        .map(|shakiness| Stabilization { shakiness, ..now });
    let smooth = Scale {
        range: (1, 60),
        neutral: 15,
        unit: "im.",
        face: &face,
        read: &read,
    };
    let smoothed = control::number(ui, knob(SMOOTHING), &smooth, now.smoothing.value())
        .and_then(|value| Level::new(value).ok())
        .map(|smoothing| Stabilization { smoothing, ..now });
    let current = match now.edges {
        Edges::Black => "black",
        Edges::Keep => "keep",
    };
    let edged = control::choice(ui, knob(EDGES), &EDGE_CHOICES, current).map(|rank| {
        let edges = if rank == 0 { Edges::Black } else { Edges::Keep };
        Stabilization { edges, ..now }
    });
    let zoomed =
        control::switch(ui, knob(ZOOM), now.zoom).map(|zoom| Stabilization { zoom, ..now });
    shaken.or(smoothed).or(edged).or(zoomed)
}
