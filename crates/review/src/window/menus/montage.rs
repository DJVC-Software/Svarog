//! Le menu Montage (SV-466) : ce qui ne se faisait qu'au clavier ou au
//! clic droit, la coupe, le marqueur, le fondu, les liens, les blocs
//! imbriqués (SV-525), l'image figée,
//! les points d'entrée et de sortie, l'extraction, le raccourci jusqu'à la
//! tête de lecture et le décalage d'une trame ; puis choisir sous la tête,
//! rouler, glisser et faire coulisser (SV-468) ; la boucle entre les
//! points (SV-481). Chaque entrée porte la
//! touche qui fait la même chose (principe 3 du guide de design).
//!
//! **Les gestes à la souris se nomment en dernier** (SV-482) : rouler,
//! glisser et faire coulisser se font aussi d'un glissé sur la timeline,
//! que le menu dit sans le faire — un glissé ne part pas d'un menu.

use egui::style::ScrollStyle;
use egui::{RichText, ScrollArea, Ui};

use super::super::style::MUTED;
use super::{Able, Command, NO_PROJECT, Offer, entry, when};

/// Ce que le cadre du menu et son écart à la barre prennent sous elle,
/// en points.
const ROOM_MARGIN: f32 = 24.0;
/// La hauteur du menu, au moins, sur un écran minuscule.
const MIN_ROOM: f32 = 120.0;

/// Les gestes à la souris de la timeline : ce qu'ils font, et comment.
const MOUSE: [(&str, &str); 4] = [
    (
        "Rouler la coupe",
        "glisser le centre du bord commun de deux clips",
    ),
    (
        "Rogner un clip seul",
        "glisser son bord, à côté de la coupe",
    ),
    ("Glisser le contenu", "Alt+glisser le clip"),
    ("Faire coulisser", "Alt+Maj+glisser le clip"),
];

/// Chaque groupe d'entrées : le libellé, la touche, la commande.
const GROUPS: [&[(&str, &str, Command)]; 5] = [
    &[
        ("Couper à la tête de lecture", "S", Command::Split),
        ("Couper toutes les pistes", "Ctrl+Maj+B", Command::SplitAll),
        ("Poser un marqueur", "M", Command::Marker),
        ("Fondu enchaîné", "Ctrl+T", Command::Fade),
    ],
    &[
        ("Lier la sélection", "", Command::Link),
        ("Délier le clip", "", Command::Unlink),
        ("Imbriquer la sélection", "Ctrl+G", Command::Nest),
        ("Désimbriquer le bloc", "Ctrl+Maj+G", Command::Unnest),
        ("Figer l'image", "", Command::Freeze),
    ],
    &[
        ("Poser l'entrée", "I", Command::SetIn),
        ("Poser la sortie", "O", Command::SetOut),
        ("Effacer les points", "Alt+X", Command::ClearPoints),
        ("Extraire entre les points", "'", Command::Extract),
        (
            "Raccourcir jusqu'à la tête (avant)",
            "Q",
            Command::TrimPrevious,
        ),
        ("Raccourcir jusqu'à la tête (après)", "W", Command::TrimNext),
        ("Lire en boucle entre les points", "Ctrl+L", Command::Loop),
    ],
    &[
        (
            "Décaler d'une image à gauche",
            "Alt+Gauche",
            Command::NudgeLeft,
        ),
        (
            "Décaler d'une image à droite",
            "Alt+Droite",
            Command::NudgeRight,
        ),
    ],
    &[
        ("Choisir le clip sous la tête", "D", Command::Under),
        ("Rouler la coupe jusqu'à la tête", "Maj+E", Command::Roll),
        (
            "Glisser le contenu d'une image à gauche",
            "Ctrl+Alt+Gauche",
            Command::Slip(-1),
        ),
        (
            "Glisser le contenu d'une image à droite",
            "Ctrl+Alt+Droite",
            Command::Slip(1),
        ),
        (
            "Faire coulisser d'une image à gauche",
            "Alt+,",
            Command::Slide(-1),
        ),
        (
            "Faire coulisser d'une image à droite",
            "Alt+.",
            Command::Slide(1),
        ),
    ],
];

/// Le menu Montage ; la commande d'une entrée qu'on vient de choisir.
///
/// Ses trente lignes passent la hauteur d'un écran de 720 points : egui
/// remonterait alors le menu sur la barre et couperait le bas. Il défile
/// plutôt, dans la place sous la barre (principe 5 du guide, SV-546).
pub(super) fn montage(ui: &mut Ui, offer: &Offer) -> Option<Command> {
    let below = ui.cursor().top() + ui.spacing().interact_size.y;
    let room = ui.ctx().content_rect().bottom() - below - ROOM_MARGIN;
    ui.menu_button("Montage", |ui| {
        // Une barre pleine, à côté des entrées : flottante, elle couvrait
        // leur bord droit, et un clic sur un raccourci la prenait.
        ui.spacing_mut().scroll = ScrollStyle::solid();
        ScrollArea::vertical()
            .max_height(room.max(MIN_ROOM))
            .show(ui, |ui| entries(ui, offer))
            .inner
    })
    .inner
    .flatten()
}

/// Les entrées du menu, puis les gestes à la souris ; la commande d'une
/// entrée qu'on vient de choisir.
fn entries(ui: &mut Ui, offer: &Offer) -> Option<Command> {
    let mut picked = None;
    for (rank, group) in GROUPS.iter().enumerate() {
        if rank > 0 {
            ui.separator();
        }
        for (label, keys, command) in *group {
            let enabled = possible(offer, command);
            picked = picked.or(entry(ui, (label, keys), enabled, command.clone()));
        }
    }
    mouse(ui);
    picked
}

/// Les gestes à la souris, en lignes muettes sous un titre.
fn mouse(ui: &mut Ui) {
    ui.separator();
    ui.label(RichText::new("À la souris").small().color(MUTED));
    for (gesture, how) in MOUSE {
        ui.label(RichText::new(format!("{gesture} : {how}")).color(MUTED));
    }
}

/// `Ok` si l'entrée de `command` est possible, sa raison sinon : sans
/// projet, rien ; pendant un appel, rien qui écrive ; un clip choisi pour
/// ce qui porte sur lui, deux points pour l'extraction.
fn possible(offer: &Offer, command: &Command) -> Result<(), &'static str> {
    let (needed, why) = match command {
        Command::Fade
        | Command::Link
        | Command::Unlink
        | Command::Nest
        | Command::Unnest
        | Command::Freeze
        | Command::NudgeLeft
        | Command::NudgeRight
        | Command::Roll
        | Command::Slip(_)
        | Command::Slide(_) => (Able::Chosen, "Aucun clip choisi"),
        Command::Extract => (Able::Points, "Poser l'entrée puis la sortie"),
        _ => (Able::Montage, NO_PROJECT),
    };
    let writes = !matches!(
        command,
        Command::SetIn | Command::SetOut | Command::ClearPoints | Command::Under | Command::Loop
    );
    if !offer.can(Able::Montage) {
        Err(NO_PROJECT)
    } else if writes && !offer.can(Able::Free) {
        Err("Un appel est en cours")
    } else {
        when(offer.can(needed), why)
    }
}
