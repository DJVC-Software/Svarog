//! La façon de jouer une opération tirée au sort (`draws`) sur l'éditeur,
//! une fonction par famille — le routage n'a pas de joker : une variante
//! oubliée ne compile pas —, sur ce que `targets` nomme par rang : une
//! opération qui ne trouve pas sa cible ne joue pas. Les refus que la
//! règle de chacune prévoit sont dans `refusal`.
//!
//! Les instants restent sur la grille du tick de 48 kHz, la scission
//! comprise : les dénominateurs ne grandissent pas d'une opération à
//! l'autre, et un débordement serait une faute, pas un tirage.

use crate::editor::Editor;
use crate::error::Error;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::property::build::{Library, fade};
use crate::timeline::property::draws::{Cut, Draw, Dress, Place, Removal, Reposition};
use crate::timeline::property::targets::{
    clip_on, cut_nth, inside, is_text, linked_nth, other_track, picked, plays_media, track_at,
};
use crate::timeline::{Insertion, Move, Trim, TrimMode};
use crate::track::tests::layer_on;

fn ticks(ticks: i64) -> Result<Timecode, Error> {
    Timecode::new(ticks, 48_000)
}

/// `[at, at + seconds)`, `at` au tick.
fn span(at: i64, seconds: i64) -> Result<TimeRange, Error> {
    TimeRange::new(ticks(at)?, Timecode::new(seconds, 1)?)
}

fn mode(ripple: bool) -> TrimMode {
    if ripple {
        TrimMode::Ripple
    } else {
        TrimMode::Plain
    }
}

/// Ce que l'opération a rendu : elle a écrit ; elle n'a pas joué, faute
/// de cible ; ou sa règle l'a refusée — ce que `refusal_fits` juge, et qui
/// doit n'avoir rien écrit, ce que l'appelant vérifie. Seule la première
/// compte parmi les opérations qui passent.
#[derive(Debug)]
pub(super) enum Played {
    Accepted,
    Skipped,
    Refused(Error),
}

impl<T> From<Result<T, Error>> for Played {
    fn from(result: Result<T, Error>) -> Self {
        match result {
            Ok(_) => Played::Accepted,
            Err(error) => Played::Refused(error),
        }
    }
}

/// Joue `draw` ; `Err` si le tirage lui-même ne se construit pas.
pub(super) fn play(editor: &mut Editor, library: &Library, draw: Draw) -> Result<Played, Error> {
    match draw {
        Draw::Place(place) => play_place(editor, library, place),
        Draw::Cut(cut) => play_cut(editor, library, cut),
        Draw::Reposition(reposition) => play_reposition(editor, library, reposition),
        Draw::Removal(removal) => play_removal(editor, removal),
        Draw::Dress(dress) => play_dress(editor, dress),
        Draw::Undo => Ok(editor.undo().into()),
        Draw::Redo => Ok(editor.redo().into()),
    }
}

/// Pose un clip neuf sur une piste qui joue un média.
fn play_place(editor: &mut Editor, library: &Library, place: Place) -> Result<Played, Error> {
    Ok(match place {
        Place::Insert {
            track,
            at,
            clip,
            ripple,
        } => {
            let Some(track) = track_at(editor, track, plays_media) else {
                return Ok(Played::Skipped);
            };
            let clip = clip.clip(editor.fresh()?, library)?;
            let insertion = Insertion {
                track,
                at: ticks(at)?,
                ripple_all_tracks: ripple,
            };
            editor.insert(clip, insertion).into()
        }
        Place::Overwrite { track, at, clip } => {
            let Some(track) = track_at(editor, track, plays_media) else {
                return Ok(Played::Skipped);
            };
            let clip = clip.clip(editor.fresh()?, library)?;
            editor.overwrite(track, ticks(at)?, clip).into()
        }
    })
}

/// Coupe dans un clip désigné par rang : scinder, rogner.
fn play_cut(editor: &mut Editor, library: &Library, cut: Cut) -> Result<Played, Error> {
    Ok(match cut {
        Cut::Split { pick, eighths } => {
            let Some((track, clip)) = picked(editor, pick) else {
                return Ok(Played::Skipped);
            };
            let rate = editor.timeline().settings().frame_rate();
            let at = inside(clip.timeline_range()?, eighths, rate)?;
            editor.split(track, at).into()
        }
        Cut::Trim {
            pick,
            edge,
            ticks: delta,
            ripple,
        } => {
            let Some((_, clip)) = picked(editor, pick) else {
                return Ok(Played::Skipped);
            };
            let trim = Trim {
                edge,
                delta: ticks(delta)?,
                mode: mode(ripple),
            };
            editor.trim(clip.id, trim, &library.catalog).into()
        }
    })
}

/// Replace un clip désigné par rang : sa place, sa source, sa place entre
/// ses voisins.
fn play_reposition(
    editor: &mut Editor,
    library: &Library,
    reposition: Reposition,
) -> Result<Played, Error> {
    let catalog = &library.catalog;
    Ok(match reposition {
        Reposition::Move { pick, to, at } => {
            let target = track_at(editor, to, plays_media);
            let Some(((_, clip), track)) = picked(editor, pick).zip(target) else {
                return Ok(Played::Skipped);
            };
            let to = Move {
                track,
                at: ticks(at)?,
            };
            editor.move_clip(clip.id, to, catalog).into()
        }
        Reposition::Slip { pick, ticks: delta } => {
            let Some((_, clip)) = picked(editor, pick) else {
                return Ok(Played::Skipped);
            };
            editor.slip(clip.id, ticks(delta)?, catalog).into()
        }
        Reposition::Slide { pick, ticks: delta } => {
            let Some((_, clip)) = picked(editor, pick) else {
                return Ok(Played::Skipped);
            };
            editor.slide(clip.id, ticks(delta)?, catalog).into()
        }
    })
}

/// Retire un clip, un intervalle d'une piste, un intervalle de toutes.
fn play_removal(editor: &mut Editor, removal: Removal) -> Result<Played, Error> {
    Ok(match removal {
        Removal::RippleDelete(pick) => {
            let Some((track, clip)) = picked(editor, pick) else {
                return Ok(Played::Skipped);
            };
            editor.ripple_delete(track, clip.id).into()
        }
        Removal::Lift { track, at, seconds } => {
            let Some(track) = track_at(editor, track, |_| true) else {
                return Ok(Played::Skipped);
            };
            editor.lift(track, span(at, seconds)?).into()
        }
        Removal::Extract { at, seconds } => editor.extract(span(at, seconds)?).into(),
    })
}

/// Habille les pistes : liens, calques, fondus.
fn play_dress(editor: &mut Editor, dress: Dress) -> Result<Played, Error> {
    Ok(match dress {
        Dress::Link(pick, other) => {
            let second = other_track(editor, pick, other.0)
                .and_then(|track| clip_on(editor, track, other.1));
            let Some(((_, first), second)) = picked(editor, pick).zip(second) else {
                return Ok(Played::Skipped);
            };
            editor.link(&[first.id, second.id]).into()
        }
        Dress::Unlink(nth) => {
            linked_nth(editor, nth).map_or(Played::Skipped, |id| editor.unlink(id).into())
        }
        Dress::AddLayer { text, at, seconds } => {
            let Some(track) = track_at(editor, text, is_text) else {
                return Ok(Played::Skipped);
            };
            let layer = layer_on(editor.fresh()?, span(at, seconds)?)?;
            editor.add_layer(track, layer).into()
        }
        Dress::SetTransition { track, cut } => {
            let Some((track, cut)) = cut_nth(editor, track, cut)? else {
                return Ok(Played::Skipped);
            };
            editor.set_transition(track, cut, fade()?).into()
        }
    })
}
