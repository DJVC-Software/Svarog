//! La carte « Style des sous-titres » d'une réplique incrustée (SV-424) :
//! le modèle de la piste (SV-423) en vignettes, puis le mot à mot — les
//! mots par groupe, la couleur du mot prononcé, s'il grossit, et l'entrée
//! du groupe. Chaque clic réécrit la langue par un seul `subtitles_set`,
//! son texte tel qu'il a été lu (`domain/subtitles/restyle.rs`).
//!
//! **Le mot à mot s'allume avec des défauts de vidéo verticale** : trois
//! mots, jaune, grossi à 115 %, entrée d'un saut. Éteint, la réplique
//! entière revient.
//!
//! Sous-titres livrés à côté, rien ne se montre : l'image n'est pas
//! touchée, aucun style ne s'y applique.

use egui::{Button, Color32, RichText, Stroke, Ui, vec2};
use svarog_timeline::{Rgba, TextPreset};

use super::column;
use super::fold::fold;
use super::text::thumb;
use crate::domain::{Edit, Highlight, SubtitleStyle, Subtitles, preset_name};
use crate::window::style::ON_ACCENT;

/// Les couleurs d'accent proposées : leur nom et leur valeur.
const ACCENTS: [(&str, &str); 4] = [
    ("Jaune", "#ffd400ff"),
    ("Vert", "#3ce68cff"),
    ("Rose", "#ff4fa3ff"),
    ("Cyan", "#00e5ffff"),
];

/// Les entrées d'un groupe : leur libellé et leur nom dans l'outil.
const ENTRANCES: [(&str, &str); 3] = [("Aucune", "none"), ("Fondu", "fade"), ("Saut", "pop")];

/// L'échelle d'un mot prononcé qui grossit, en pour cent.
const GROWN: i32 = 115;

/// La hauteur d'un bouton de la carte, en points (guide § 5).
const TARGET: f32 = 24.0;

/// La carte des sous-titres `subtitles`, s'ils sont incrustés ;
/// l'écriture qu'un clic demande, si `free` la permet.
pub(super) fn show(ui: &mut Ui, subtitles: &Subtitles, free: bool) -> Option<Edit> {
    let held = subtitles.style()?;
    let wanted = fold(ui, "Style des sous-titres", |ui| {
        ui.add_enabled_ui(free, |ui| card(ui, held)).inner
    })?;
    Edit::restyle(subtitles, wanted)
}

/// Les vignettes et le mot à mot ; le style qu'un clic demande.
fn card(ui: &mut Ui, held: &SubtitleStyle) -> Option<SubtitleStyle> {
    let mut wanted = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(8.0, 8.0);
        for preset in TextPreset::ALL {
            if thumb::show(ui, preset).clicked() {
                let mut style = held.clone();
                style.preset = Some(preset_name(preset).to_owned());
                wanted = Some(style);
            }
        }
    });
    ui.add_space(8.0);
    let highlight = column::grid(ui, "sous-titres", 2, |ui| rows(ui, held.karaoke.as_ref()));
    if let Some(asked) = highlight {
        let mut style = held.clone();
        style.karaoke = match asked {
            Asked::Off => None,
            Asked::Set(karaoke) => Some(karaoke),
        };
        wanted = Some(style);
    }
    wanted
}

/// Le mot à mot demandé d'un clic : éteint, ou réglé ainsi.
enum Asked {
    Off,
    Set(Highlight),
}

/// Les lignes du mot à mot ; ce qu'un clic demande.
fn rows(ui: &mut Ui, held: Option<&Highlight>) -> Option<Asked> {
    column::label(ui, "Mot à mot");
    let on = held.is_some();
    let switched = ui.add(toggle(on, "Mot à mot")).clicked();
    ui.end_row();
    let asked = match held {
        Some(held) => settings(ui, held).or(lettering(ui, held)).map(Asked::Set),
        None => None,
    };
    match (switched, on) {
        (true, true) => Some(Asked::Off),
        (true, false) => Some(Asked::Set(vertical())),
        (false, _) => asked,
    }
}

/// Les mots par groupe, le surlignage et l'animation de `held` ; le
/// surlignage qu'un clic demande.
fn settings(ui: &mut Ui, held: &Highlight) -> Option<Highlight> {
    let mut asked = None;
    let mut change = |edit: &dyn Fn(&mut Highlight)| {
        let mut changed = held.clone();
        edit(&mut changed);
        asked = Some(changed);
    };
    row(ui, "Mots par groupe", |ui| {
        for size in 1..=5 {
            if ui
                .add(toggle(held.words_per_group == size, &size.to_string()))
                .clicked()
            {
                change(&|it| it.words_per_group = size);
            }
        }
    });
    row(ui, "Surlignage", |ui| {
        for (name, accent) in ACCENTS {
            if ui
                .add(swatch(name, accent, held.accent == accent))
                .clicked()
            {
                change(&|it| accent.clone_into(&mut it.accent));
            }
        }
        let grown = held.scale_percent > 100;
        if ui.add(toggle(grown, "Grossi")).clicked() {
            change(&|it| it.scale_percent = if grown { 100 } else { GROWN });
        }
    });
    row(ui, "Animation", |ui| {
        for (label, entrance) in ENTRANCES {
            if ui.add(toggle(held.entrance == entrance, label)).clicked() {
                change(&|it| entrance.clone_into(&mut it.entrance));
            }
        }
    });
    asked
}

/// Les capitales et le saut du mot dit ; le surlignage qu'un clic
/// demande.
fn lettering(ui: &mut Ui, held: &Highlight) -> Option<Highlight> {
    let mut asked = None;
    row(ui, "Mots", |ui| {
        if ui.add(toggle(held.uppercase, "Majuscules")).clicked() {
            asked = Some(Highlight {
                uppercase: !held.uppercase,
                ..held.clone()
            });
        }
        if ui.add(toggle(held.word_pop, "Saut du mot")).clicked() {
            asked = Some(Highlight {
                word_pop: !held.word_pop,
                ..held.clone()
            });
        }
    });
    asked
}

/// Une ligne de la grille : son libellé, puis ses boutons serrés.
fn row(ui: &mut Ui, label: &str, buttons: impl FnOnce(&mut Ui)) {
    column::label(ui, label);
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        buttons(ui);
    });
    ui.end_row();
}

/// Un bouton qui reste allumé quand il est choisi.
fn toggle(on: bool, label: &str) -> Button<'static> {
    Button::selectable(on, label.to_owned()).min_size(vec2(TARGET, TARGET))
}

/// Une pastille de la couleur `accent`, nommée `name`, cerclée si elle est
/// la couleur choisie.
fn swatch(name: &str, accent: &str, chosen: bool) -> Button<'static> {
    let fill = accent.parse::<Rgba>().map_or(Color32::GRAY, |rgba| {
        Color32::from_rgba_unmultiplied(rgba.r, rgba.g, rgba.b, rgba.a)
    });
    let edge = if chosen {
        Stroke::new(2.0, Color32::WHITE)
    } else {
        Stroke::new(1.0, ON_ACCENT)
    };
    Button::new(RichText::new(name).size(0.1).color(fill))
        .fill(fill)
        .stroke(edge)
        .min_size(vec2(TARGET, TARGET))
}

/// Le mot à mot d'une vidéo verticale : trois mots, jaune, grossi, d'un
/// saut.
fn vertical() -> Highlight {
    Highlight {
        words_per_group: 3,
        accent: ACCENTS[0].1.to_owned(),
        scale_percent: GROWN,
        entrance: "pop".to_owned(),
        uppercase: false,
        word_pop: false,
        max_width_percent: None,
    }
}
