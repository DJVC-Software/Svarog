//! Le clavier qui mène la lecture et la tête de lecture (SV-366, SV-398),
//! sans un appel d'écriture : ce que les monteurs tiennent sous la main
//! gauche dans Premiere, Resolve ou `CapCut`. Les touches qui écrivent sont
//! à la main (`grip/keyed.rs`), l'aide qui les dit toutes dans `help.rs`.
//!
//! **La tête de lecture** : flèche gauche et flèche droite, une trame
//! avant ou après, à la cadence que le serveur a rendue ; sous Maj, une
//! seconde, posée sur la trame qui la contient ; flèche haut et flèche
//! bas, la coupe précédente ou suivante (`domain/scene/cuts.rs`), et sous
//! Maj le marqueur précédent ou suivant (SV-466) ; Début
//! et Fin, le début et la fin de la timeline.
//!
//! **La lecture** (SV-481) : Espace lit ou arrête ; L lit, et chaque L
//! de plus double la vitesse jusqu'à ×8 ; J fait de même en arrière ; K
//! arrête ; K tenu, L et J avancent ou reculent d'une trame ; Ctrl+L met
//! la boucle entre l'entrée et la sortie, ou l'ôte. **Ctrl d'abord**,
//! comme Maj pour les flèches.
//!
//! **Maj d'abord.** egui tient une touche sans modificateur pour pressée
//! sous Maj aussi (`Modifiers::matches_logically`) : lue en premier, la
//! flèche seule prendrait Maj+flèche.
//!
//! **Rien sous un widget qui tient le clavier**, pour les flèches et
//! Espace : un bouton pris par Tab se presse par Espace, et egui y mène le
//! focus aux flèches. Les lettres ne s'arrêtent que sous un champ de
//! texte, où elles s'écrivent.

use egui::{Context, Key, Modifiers, Ui};
use svarog_timeline::{FrameRate, Timecode};

use super::timeline::Sight;
use crate::domain::Scene;

/// Mène la tête de lecture de `sight` au clavier, sur la grille de la
/// cadence de `scene`, entre le début et la fin de la timeline.
pub(super) fn steer(ui: &Ui, scene: &Scene, sight: &mut Sight) {
    // Sous Alt, les flèches décalent la sélection (`grip/keyed.rs`).
    if ui.ctx().egui_wants_keyboard_input() || ui.ctx().input(|input| input.modifiers.alt) {
        return;
    }
    let moved = ui
        .ctx()
        .input_mut(|input| {
            let mut pressed = |modifiers, key| input.consume_key(modifiers, key);
            if pressed(Modifiers::SHIFT, Key::ArrowLeft) {
                Some(Leap::Second(-1))
            } else if pressed(Modifiers::SHIFT, Key::ArrowRight) {
                Some(Leap::Second(1))
            } else if pressed(Modifiers::SHIFT, Key::ArrowUp) {
                Some(Leap::PreviousMarker)
            } else if pressed(Modifiers::SHIFT, Key::ArrowDown) {
                Some(Leap::NextMarker)
            } else {
                [
                    Key::ArrowLeft,
                    Key::ArrowRight,
                    Key::ArrowUp,
                    Key::ArrowDown,
                ]
                .into_iter()
                .chain([Key::Home, Key::End])
                .find(|key| pressed(Modifiers::NONE, *key))
                .map(Leap::of)
            }
        })
        .and_then(|leap| jump(scene, sight.playhead, leap));
    if let Some(at) = moved {
        sight.playhead = at;
    }
}

/// Où `leap` mène la tête de lecture `playhead` dans `scene`, entre le
/// début et la fin de la timeline ; `None` s'il ne mène nulle part. Les
/// boutons du transport (`monitor/transport.rs`) passent par ici aussi.
pub(super) fn jump(scene: &Scene, playhead: Timecode, leap: Leap) -> Option<Timecode> {
    let end = scene.facts().duration.max(Timecode::ZERO);
    let at = leap.from(playhead, scene, end)?;
    Some(at.clamp(Timecode::ZERO, end))
}

/// Où une touche, ou un bouton du transport, mène la tête de lecture.
#[derive(Debug, Clone, Copy)]
pub(super) enum Leap {
    /// D'autant de trames.
    Frame(i64),
    /// D'autant de secondes, posée sur une trame.
    Second(i64),
    /// À la coupe précédente.
    PreviousCut,
    /// À la coupe suivante.
    NextCut,
    /// Au marqueur précédent (SV-466).
    PreviousMarker,
    /// Au marqueur suivant.
    NextMarker,
    /// Au début de la timeline.
    Start,
    /// À sa fin.
    End,
}

impl Leap {
    /// Le saut d'une touche sans modificateur.
    const fn of(key: Key) -> Self {
        match key {
            Key::ArrowLeft => Self::Frame(-1),
            Key::ArrowRight => Self::Frame(1),
            Key::ArrowUp => Self::PreviousCut,
            Key::ArrowDown => Self::NextCut,
            Key::Home => Self::Start,
            _ => Self::End,
        }
    }

    /// L'instant où le saut mène depuis `playhead` dans `scene`, dont la
    /// timeline finit en `end` ; `None` s'il ne mène nulle part.
    fn from(self, playhead: Timecode, scene: &Scene, end: Timecode) -> Option<Timecode> {
        let rate = scene.frame_rate();
        match self {
            Self::Frame(count) => {
                let frame = playhead.frame_containing(rate).ok()?;
                Timecode::from_frames(frame.checked_add(count)?, rate).ok()
            }
            Self::Second(count) => second(playhead, count, rate),
            Self::PreviousCut => scene.previous_cut(playhead),
            Self::NextCut => scene.next_cut(playhead),
            Self::PreviousMarker => scene.previous_marker(playhead),
            Self::NextMarker => scene.next_marker(playhead),
            Self::Start => Some(Timecode::ZERO),
            Self::End => Some(end),
        }
    }
}

/// `playhead` décalée de `count` secondes, posée sur la trame qui contient
/// l'instant atteint : à 29,97 i/s, une seconde ne fait pas un nombre
/// entier de trames.
fn second(playhead: Timecode, count: i64, rate: FrameRate) -> Option<Timecode> {
    let reached = playhead.checked_add(Timecode::new(count, 1).ok()?).ok()?;
    let frame = reached.frame_containing(rate).ok()?;
    Timecode::from_frames(frame, rate).ok()
}

/// Ce qu'une touche de lecture demande (SV-481).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Drive {
    /// Espace : lire en avant à ×1, ou arrêter.
    Toggle,
    /// L, ou J si vrai : lire dans ce sens, ou plus vite.
    Shuttle(bool),
    /// K : arrêter.
    Halt,
    /// K tenu et L ou J : une trame après, ou avant.
    Step(i64),
    /// Ctrl+L : la boucle entre l'entrée et la sortie, ou plus de boucle.
    Loop,
}

/// La touche de lecture pressée pendant l'image, prise ; `None` sans
/// elle. Sous un champ de texte, Espace seul, et seulement s'il ne tient
/// pas le clavier.
pub(super) fn drive(ctx: &Context) -> Option<Drive> {
    let space = !ctx.egui_wants_keyboard_input()
        && ctx.input_mut(|input| input.consume_key(Modifiers::NONE, Key::Space));
    if space {
        return Some(Drive::Toggle);
    }
    if ctx.text_edit_focused() {
        return None;
    }
    ctx.input_mut(|input| {
        let held = input.key_down(Key::K);
        let mut pressed = |modifiers, key| input.consume_key(modifiers, key);
        if pressed(Modifiers::COMMAND, Key::L) {
            Some(Drive::Loop)
        } else if pressed(Modifiers::NONE, Key::L) {
            Some(if held {
                Drive::Step(1)
            } else {
                Drive::Shuttle(false)
            })
        } else if pressed(Modifiers::NONE, Key::J) {
            Some(if held {
                Drive::Step(-1)
            } else {
                Drive::Shuttle(true)
            })
        } else if pressed(Modifiers::NONE, Key::K) {
            Some(Drive::Halt)
        } else {
            None
        }
    })
}
