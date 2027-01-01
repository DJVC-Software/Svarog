//! Le menu du clic droit sur un clip (SV-399) : ce que Premiere, Resolve
//! et `CapCut` y offrent, chaque entrée une seule écriture, son raccourci
//! en regard. Le clic droit choisit d'abord le clip s'il ne l'est pas
//! (`grip.rs`) : le menu agit sur la sélection, comme le clavier.
//!
//! **Copier met aussi un mot dans le presse-papiers du système.** eframe
//! ne rend COMMAND+V à la fenêtre (`Event::Paste`) que si ce
//! presse-papiers porte du texte : sans lui, coller au clavier après une
//! copie du menu ne ferait rien (`keyed.rs`).
//!
//! **Imbriquer** fait un bloc de la sélection ; sur un bloc, l'entrée le
//! désimbrique (SV-525).
//!
//! **Les fondus enchaînés** (SV-400) : une entrée par bord du clip qu'une
//! coupe joint à son voisin, sur sa piste, qui pose le fondu par défaut ou
//! retire celui que la coupe porte. Un bord sans voisin n'en a pas.
//!
//! **La vitesse fixe n'y est pas** : elle se tape dans l'inspecteur du
//! clip, que le clic droit vient de choisir. Le temps du clip y est
//! (SV-428) : figer l'image à la tête de lecture — deux secondes, une
//! autre durée se règle dans l'inspecteur —, lire à l'envers ou à
//! l'endroit, et les trois rampes de vitesse, comme la
//! « Vitesse » de `CapCut`. Une image figée ne se refige ni ne se rampe :
//! ces entrées-là y sont grisées.

use egui::{Button, Response, Ui};
use svarog_timeline::{SpeedRamp, Timecode, TrackKind};

use super::Action;
use crate::domain::{Block, Gap, Lane};

/// Ce que COMMAND+C met dans le presse-papiers du système.
pub(super) const CLIPBOARD: &str = "clip Svarog";

/// Les entrées du menu, leur raccourci, et ce qu'elles demandent ; la
/// liaison se dit selon le clip.
const ENTRIES: [(&str, &str, Action); 8] = [
    ("Couper à la tête de lecture", "S", Action::Split),
    ("Copier", "Ctrl+C", Action::Copy),
    ("Coller à la tête de lecture", "Ctrl+V", Action::Paste),
    ("Dupliquer", "Ctrl+D", Action::Duplicate),
    ("Lier la sélection", "", Action::Link),
    ("Imbriquer la sélection", "Ctrl+G", Action::Nest),
    ("Supprimer", "Suppr", Action::Delete(Gap::Close)),
    (
        "Supprimer en laissant le trou",
        "Maj+Suppr",
        Action::Delete(Gap::Leave),
    ),
];

/// Les entrées de fondu, selon le bord et selon que la coupe en porte un.
const FADES: [[&str; 2]; 2] = [
    [
        "Fondu enchaîné avec le précédent",
        "Retirer le fondu avec le précédent",
    ],
    [
        "Fondu enchaîné avec le suivant",
        "Retirer le fondu avec le suivant",
    ],
];

/// Le menu du clic droit sur le clip `block` de la piste `lane`, que
/// `response` a dessiné, vrai s'il est un bloc imbriqué ; l'action d'une
/// entrée qu'on vient de cliquer.
pub(super) fn show(
    response: &Response,
    lane: &Lane,
    (block, nested): (&Block, bool),
) -> Option<Action> {
    let mut chosen = None;
    response.context_menu(|ui| {
        chosen = entries(ui, block, nested)
            .or_else(|| fades(ui, lane, block))
            .or_else(|| timing(ui, lane, block));
    });
    chosen
}

/// Les entrées de fondu des bords de `block` qu'une coupe de `lane` joint
/// à un voisin, sous un séparateur.
fn fades(ui: &mut Ui, lane: &Lane, block: &Block) -> Option<Action> {
    let edges = [block.span.start(), block.span.end()];
    let cuts: Vec<(Timecode, bool, [&str; 2])> = edges
        .into_iter()
        .zip(FADES)
        .filter_map(|(at, labels)| Some((at, lane.fade_at(at)?, labels)))
        .collect();
    if !cuts.is_empty() {
        ui.separator();
    }
    let mut chosen = None;
    for (at, faded, [set, unset]) in cuts {
        if ui.button(if faded { unset } else { set }).clicked() {
            ui.close();
            chosen = Some(Action::Fade(Some(at)));
        }
    }
    chosen
}

/// Les rampes de vitesse, dans l'ordre du menu.
const RAMPS: [(&str, SpeedRamp); 3] = [
    ("Vitesse : rampe montante", SpeedRamp::Rising),
    ("Vitesse : rampe descendante", SpeedRamp::Falling),
    ("Vitesse : lent, rapide, lent", SpeedRamp::Montage),
];

/// Les entrées du temps du clip (SV-428), sous un séparateur.
fn timing(ui: &mut Ui, lane: &Lane, block: &Block) -> Option<Action> {
    ui.separator();
    let still = block.freeze;
    let video = lane.kind == TrackKind::Video;
    let mut chosen = None;
    let frozen = ui.add_enabled(
        video && !still,
        Button::new("Figer l'image à la tête de lecture"),
    );
    if frozen.clicked() {
        chosen = Some(Action::Freeze);
    }
    let sense = if block.reverse {
        "Lire à l'endroit"
    } else {
        "Lire à l'envers"
    };
    if ui.button(sense).clicked() {
        chosen = Some(Action::Reverse);
    }
    // À plat plutôt qu'en sous-menu : la flèche d'un sous-menu d'egui
    // manque à la police de la fenêtre.
    for (label, ramp) in RAMPS {
        if ui.add_enabled(!still, Button::new(label)).clicked() {
            chosen = Some(Action::Ramp(ramp));
        }
    }
    if chosen.is_some() {
        ui.close();
    }
    chosen
}

/// Les entrées, « Délier » à la place de « Lier la sélection » sur un clip
/// lié, « Désimbriquer » à la place d'« Imbriquer » sur un bloc (SV-525) ;
/// le menu se referme sur celle qu'on clique.
fn entries(ui: &mut Ui, block: &Block, nested: bool) -> Option<Action> {
    let mut chosen = None;
    for (label, keys, action) in ENTRIES {
        let (label, keys, action) = match action {
            Action::Link if block.link.is_some() => ("Délier", keys, Action::Unlink),
            Action::Nest if nested => ("Désimbriquer le bloc", "Ctrl+Maj+G", Action::Unnest),
            _ => (label, keys, action),
        };
        let button = Button::new(label);
        let button = if keys.is_empty() {
            button
        } else {
            button.shortcut_text(keys)
        };
        if ui.add(button).clicked() {
            if action == Action::Copy {
                ui.ctx().copy_text(CLIPBOARD.to_owned());
            }
            ui.close();
            chosen = Some(action);
        }
    }
    chosen
}
