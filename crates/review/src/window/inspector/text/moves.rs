//! La carte « Animation » d'un titre (SV-427) : l'entrée et la sortie en
//! vignettes qui jouent leur geste au survol, puis la durée de chacune,
//! glissée comme toute section de l'inspecteur (`dial.rs`). Chaque geste
//! part en un seul `text_layer_edit { op: "update" }`, entrée et sortie
//! ensemble (`domain/edit/motion.rs`).
//!
//! **La durée suit le geste.** Choisir un geste là où il n'y en avait
//! pas pose sa durée usuelle (0,5 s, 0,12 s pour le pop) ; passer d'un
//! geste à un autre garde la durée réglée.

use egui::{RichText, Ui, vec2};
use svarog_timeline::{Animation, AnimationKind, TextMotion, Timecode};

use super::super::column;
use super::super::dial::{Asked, Held, Member, Panel, dials, member};
use super::super::fold::fold;
use super::cue;
use crate::domain::ItemId;
use crate::window::style::MUTED;

/// Les gestes d'une rangée, dans l'ordre de la carte.
const KINDS: [Option<AnimationKind>; 10] = [
    None,
    Some(AnimationKind::Fade),
    Some(AnimationKind::Pop),
    Some(AnimationKind::Zoom),
    Some(AnimationKind::Bounce),
    Some(AnimationKind::SlideUp),
    Some(AnimationKind::SlideDown),
    Some(AnimationKind::SlideLeft),
    Some(AnimationKind::SlideRight),
    Some(AnimationKind::Typewriter),
];

/// Le geste qu'une vignette cliquée demande, `None` pour « Aucun ».
struct Picked(Option<AnimationKind>);

/// Les gestes d'un titre et leurs durées, en millisecondes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Moves {
    entrance: Option<AnimationKind>,
    exit: Option<AnimationKind>,
    entrance_ms: i32,
    exit_ms: i32,
}

const MEMBERS: [Member; 2] = [
    member("Durée d'entrée", "ms", 5.0),
    member("Durée de sortie", "ms", 5.0),
];

/// Les bornes du domaine, en millisecondes.
const BOUNDS: (i32, i32) = (100, 2000);

const PANEL: Panel<Moves> = Panel {
    title: "Animation",
    members: &MEMBERS,
    neutral: Moves {
        entrance: None,
        exit: None,
        entrance_ms: 500,
        exit_ms: 500,
    },
    read,
    write,
    more: None,
};

/// La carte des gestes `motion` du titre `id` ; les gestes qu'un clic ou
/// un glissé relâché demande.
pub(super) fn show(
    ui: &mut Ui,
    (id, motion): (&ItemId, TextMotion),
    open: bool,
) -> Option<TextMotion> {
    let now = moves(motion);
    let held = Held {
        clip: id,
        value: now,
        open,
        marks: &[],
    };
    let asked = fold(ui, PANEL.title, |ui| {
        let entrance = ui
            .add_enabled_ui(open, |ui| row(ui, "Entrée", now.entrance))
            .inner;
        let exit = ui
            .add_enabled_ui(open, |ui| row(ui, "Sortie", now.exit))
            .inner;
        ui.add_space(4.0);
        let timed = column::grid(ui, PANEL.title, 2, |ui| dials(ui, &PANEL, &held));
        let timed = timed.and_then(|asked| match asked {
            Asked::Value(moves) => Some(moves),
            Asked::Key(..) => None,
        });
        entrance
            .map(|Picked(kind)| chosen(now, kind, true))
            .or_else(|| exit.map(|Picked(kind)| chosen(now, kind, false)))
            .or(timed)
    })?;
    motion_of(asked)
}

/// Une rangée de vignettes sous son titre ; le geste cliqué.
fn row(ui: &mut Ui, side: &str, now: Option<AnimationKind>) -> Option<Picked> {
    ui.label(RichText::new(side).color(MUTED));
    let mut asked = None;
    ui.horizontal_wrapped(|ui| {
        ui.spacing_mut().item_spacing = vec2(4.0, 4.0);
        for kind in KINDS {
            let label = format!("{side} : {}", cue::name(kind));
            if cue::show(ui, kind, &label, kind == now).clicked() {
                asked = Some(Picked(kind));
            }
        }
    });
    asked
}

/// `now` dont le côté d'entrée (ou de sortie) prend `kind`, sa durée
/// usuelle s'il n'y avait pas de geste.
fn chosen(now: Moves, kind: Option<AnimationKind>, entrance: bool) -> Moves {
    let (before, ms) = if entrance {
        (now.entrance, now.entrance_ms)
    } else {
        (now.exit, now.exit_ms)
    };
    let usual = |kind: AnimationKind| millis(Animation::usual(kind));
    let ms = match (before, kind) {
        (None, Some(kind)) => usual(kind),
        _ => ms,
    };
    let mut moves = now;
    if entrance {
        (moves.entrance, moves.entrance_ms) = (kind, ms);
    } else {
        (moves.exit, moves.exit_ms) = (kind, ms);
    }
    moves
}

/// Les gestes de `motion`, une demi-seconde du côté qui n'en a pas.
fn moves(motion: TextMotion) -> Moves {
    let side = |animation: Option<Animation>| {
        animation.map_or((None, 500), |it| (Some(it.kind), millis(it.duration())))
    };
    let (entrance, entrance_ms) = side(motion.entrance);
    let (exit, exit_ms) = side(motion.exit);
    Moves {
        entrance,
        exit,
        entrance_ms,
        exit_ms,
    }
}

/// Les gestes du domaine ; `None` si une durée sort des bornes.
fn motion_of(moves: Moves) -> Option<TextMotion> {
    let side = |kind: Option<AnimationKind>, ms: i32| -> Option<Option<Animation>> {
        let Some(kind) = kind else {
            return Some(None);
        };
        let duration = Timecode::new(i64::from(ms), 1000).ok()?;
        Animation::new(kind, duration).ok().map(Some)
    };
    Some(TextMotion {
        entrance: side(moves.entrance, moves.entrance_ms)?,
        exit: side(moves.exit, moves.exit_ms)?,
    })
}

/// `duration` en millisecondes, arrondies.
fn millis(duration: Timecode) -> i32 {
    let den = i64::from(duration.den().get());
    let ms = (duration.num() * 1000 + den / 2) / den;
    i32::try_from(ms).unwrap_or(BOUNDS.1)
}

fn read(moves: Moves, rank: usize) -> i32 {
    if rank == 0 {
        moves.entrance_ms
    } else {
        moves.exit_ms
    }
}

fn write(moves: Moves, rank: usize, value: i32) -> Moves {
    let value = value.clamp(BOUNDS.0, BOUNDS.1);
    let mut changed = moves;
    if rank == 0 {
        changed.entrance_ms = value;
    } else {
        changed.exit_ms = value;
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choosing_a_move_where_there_was_none_takes_its_usual_duration() {
        let picked = chosen(PANEL.neutral, Some(AnimationKind::Pop), true);
        assert_eq!(picked.entrance, Some(AnimationKind::Pop));
        assert_eq!(picked.entrance_ms, 120);
    }

    #[test]
    fn changing_a_move_keeps_the_duration_set() {
        let mut faded = PANEL.neutral;
        (faded.exit, faded.exit_ms) = (Some(AnimationKind::Fade), 800);
        let zoomed = chosen(faded, Some(AnimationKind::Zoom), false);
        assert_eq!(zoomed.exit_ms, 800);
    }

    #[test]
    fn a_duration_beyond_its_bounds_stops_at_the_bound() {
        assert_eq!(write(PANEL.neutral, 0, 5000).entrance_ms, 2000);
        assert_eq!(write(PANEL.neutral, 1, 3).exit_ms, 100);
    }

    #[test]
    fn moves_read_back_the_motion_they_write() -> Result<(), Box<dyn std::error::Error>> {
        let pop = Animation::new(AnimationKind::Pop, Timecode::new(3, 25)?)?;
        let motion = TextMotion {
            entrance: Some(pop),
            exit: None,
        };
        assert_eq!(motion_of(moves(motion)), Some(motion));
        Ok(())
    }
}
