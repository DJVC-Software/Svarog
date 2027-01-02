//! Les lignes d'équilibre de la carte Audio d'un clip (SV-414) :
//! « Normaliser » l'amène à une sonie cible, mesurée puis posée en un seul
//! `set_clip` du volume ; « Baisser sous » fait baisser sa piste pendant
//! les clips d'une autre — la musique sous la voix —, un `set_track`.
//!
//! **La cible se choisit avant le clic** : −14 LUFS par défaut, ce que
//! `TikTok`, Instagram et `YouTube` visent ; −16 pour une voix seule, −23
//! pour la diffusion. Le choix tient dans la mémoire d'egui, d'un clip à
//! l'autre, sans rien écrire. Sans la place des trois boutons, ils se
//! replient en une liste, et l'inspecteur garde sa largeur (SV-492).

use egui::{Button, Color32, Id, TextStyle, Ui};

use super::super::rack::sounds;
use super::clip::Clip;
use super::column;
use super::dial::{Asked, Held, Panel, dials, member};
use super::dropdown::Dropdown;
use crate::domain::{Ducking, Edit, Lane, TARGETS, TrackId};

/// Le libellé du bouton qui normalise.
const NORMALIZE: &str = "Normaliser";
/// Le libellé de sa ligne : ce qu'on choisit avant de cliquer.
const TARGET: &str = "Sonie cible";
/// Le libellé du choix de la piste qui parle.
const UNDER: &str = "Baisser sous";
/// Le choix d'aucune piste.
const NONE: &str = "Aucune piste";
/// Ce que le survol de « Normaliser » explique.
const NORMALIZE_HINT: &str =
    "Mesure la sonie du clip et règle son volume pour l'amener à la cible (400 % au plus)";
/// La baisse d'une piste qu'on vient de mettre sous une autre, en dB :
/// celle que le contrôle du mix exige (SV-474).
const DEPTH: i32 = svarog_timeline::Duck::DEFAULT_DEPTH.value();

/// La baisse, un réglage glissé de 1 à 30 dB.
const DEPTH_PANEL: Panel<i32> = Panel {
    title: "Baisse",
    members: &[member("Baisse", "dB", 0.1)],
    neutral: DEPTH,
    read: |depth, _| depth,
    write: |_, _, depth| depth.clamp(1, 30),
    more: None,
};

/// Les lignes de `clip` ; l'écriture que l'une demande.
pub(super) fn rows(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Edit> {
    let normalized = normalize(ui, clip, open);
    let ducked = duck(ui, clip, open);
    normalized.or(ducked)
}

/// La ligne de la sonie cible : les trois cibles, puis « Normaliser ».
fn normalize(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Edit> {
    let named = column::label(ui, TARGET);
    let id = Id::new("normaliser-cible");
    let mut target = ui.data(|data| data.get_temp(id)).unwrap_or(TARGETS[0]);
    let clicked = ui
        .horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = 4.0;
            if ui.available_width() >= needed(ui) {
                spread(ui, &mut target);
            } else {
                folded(ui, &mut target, named.id);
            }
            ui.add_enabled(open, Button::new(NORMALIZE))
                .on_hover_text(NORMALIZE_HINT)
                .clicked()
        })
        .inner;
    ui.data_mut(|data| data.insert_temp(id, target));
    ui.end_row();
    clicked
        .then(|| Edit::normalize(clip.scene, &clip.block.id, target))
        .flatten()
}

/// La largeur de la ligne, les trois cibles en boutons : mesurée dans la
/// police des boutons, pour qu'elle se replie dans l'image même où elle
/// ne tiendrait plus (SV-492).
fn needed(ui: &Ui) -> f32 {
    let font = TextStyle::Button.resolve(ui.style());
    // L'écart après chaque bouton, le dernier compris : une marge.
    let padding = 2.0 * ui.spacing().button_padding.x + ui.spacing().item_spacing.x;
    let texts = TARGETS.iter().map(|choice| named(*choice));
    let texts = texts.chain([NORMALIZE.to_owned()]);
    let widths = texts.map(|text| {
        let galley = ui
            .painter()
            .layout_no_wrap(text, font.clone(), Color32::PLACEHOLDER);
        galley.size().x + padding
    });
    widths.sum()
}

/// Les trois cibles en boutons, celle de `target` allumée.
fn spread(ui: &mut Ui, target: &mut i32) {
    for choice in TARGETS {
        let chosen = *target == choice;
        if ui.add(Button::selectable(chosen, named(choice))).clicked() {
            *target = choice;
        }
    }
}

/// Les trois cibles repliées en une liste, nommée par le libellé `label` :
/// un inspecteur étroit garde la ligne entière, « Normaliser » compris
/// (SV-492).
fn folded(ui: &mut Ui, target: &mut i32, label: Id) {
    let shown = named(*target);
    let list = Dropdown {
        id: Id::new("normaliser-cibles"),
        shown: &shown,
        label,
        width: ui.spacing().combo_width,
    };
    let chosen = list.show(ui, |ui, choices| {
        let mut chosen = None;
        for choice in TARGETS {
            if choices.add(ui, choice == *target, &named(choice)).clicked() {
                chosen = Some(choice);
            }
        }
        chosen
    });
    if let Some(chosen) = chosen {
        *target = chosen;
    }
}

/// La cible `lufs`, nommée comme son bouton.
fn named(lufs: i32) -> String {
    format!("{} LUFS", shown(lufs))
}

/// Les lignes de « Baisser sous » : la piste qui parle, puis la baisse
/// quand il y en a une.
fn duck(ui: &mut Ui, clip: &Clip<'_>, open: bool) -> Option<Edit> {
    let lane = clip.lane;
    let named = column::label(ui, UNDER);
    let chosen = ui
        .add_enabled_ui(open, |ui| under(ui, clip, named.id))
        .inner;
    ui.end_row();
    let deepened = lane.duck.as_ref().and_then(|duck| {
        let held = Held {
            clip: &clip.block.id,
            value: duck.depth,
            open,
            marks: &[],
        };
        let Asked::Value(depth) = dials(ui, &DEPTH_PANEL, &held)? else {
            return None;
        };
        Some(Ducking {
            depth,
            ..duck.clone()
        })
    });
    if deepened.is_some() {
        return Edit::duck(clip.scene, &lane.track_id, deepened);
    }
    (chosen != lane.duck)
        .then(|| Edit::duck(clip.scene, &lane.track_id, chosen))
        .flatten()
}

/// Le choix de la piste qui parle parmi les autres qui sonnent, nommé par
/// le libellé `label` pour qui le lit à la voix ; le ducking qu'il laisse,
/// le même tant que rien n'est choisi.
fn under(ui: &mut Ui, clip: &Clip<'_>, label: Id) -> Option<Ducking> {
    let lane = clip.lane;
    let chosen = lane.duck.clone();
    let others = clip.scene.lanes().iter();
    let others: Vec<&Lane> = others
        .filter(|other| sounds(other) && other.track_id != lane.track_id)
        .collect();
    let named = |duck: Option<&Ducking>| {
        let under = duck.and_then(|duck| others.iter().find(|o| o.track_id == duck.under));
        under.map_or(NONE, |under| under.name.as_str())
    };
    let list = Dropdown {
        id: Id::new(("baisser-sous", &lane.track_id.0)),
        shown: named(chosen.as_ref()),
        label,
        width: ui.spacing().combo_width,
    };
    let depth = chosen.as_ref().map_or(DEPTH, |duck| duck.depth);
    let under = |id: &TrackId| chosen.as_ref().is_some_and(|duck| duck.under == *id);
    let picked = list.show(ui, |ui, choices| {
        let mut picked = choices
            .add(ui, chosen.is_none(), NONE)
            .clicked()
            .then_some(None);
        for other in &others {
            if choices
                .add(ui, under(&other.track_id), &other.name)
                .clicked()
            {
                let under = other.track_id.clone();
                picked = Some(Some(Ducking { under, depth }));
            }
        }
        picked
    });
    picked.unwrap_or(chosen)
}

/// `lufs` avec le vrai signe moins, comme les décibels du volume.
fn shown(lufs: i32) -> String {
    format!("{lufs}").replace('-', "\u{2212}")
}
