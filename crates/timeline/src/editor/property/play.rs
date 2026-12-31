//! La façon de jouer un geste tiré au sort (`draw`) sur l'éditeur, en
//! nommant pistes et clips par leur rang du moment.

use crate::catalog::MediaCatalog;
use crate::clip::Clip;
use crate::editor::Editor;
use crate::editor::property::draw::{Draw, Pick};
use crate::editor::property::gesture::play_gesture;
use crate::editor::tests::{fade, layer, marker, region, seconds_at};
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::media_ref::MediaRef;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::timeline::{Insertion, Move, Trim, TrimMode};
use crate::track::{Track, TrackKind};

pub(super) fn ticks(ticks: i64) -> Result<Timecode, Error> {
    Timecode::new(ticks, 48_000)
}

fn seconds(seconds: i64) -> Result<Timecode, Error> {
    Timecode::new(seconds, 1)
}

/// `[a, b)` ou `[b, a)` au tick, jamais vide.
fn between(a: i64, b: i64) -> Result<TimeRange, Error> {
    let (start, end) = (a.min(b), a.max(b) + 1);
    TimeRange::between(ticks(start)?, ticks(end)?)
}

/// La piste de rang `rank`, s'il y en a une.
fn track_at(editor: &Editor, rank: usize) -> Option<TrackId> {
    let tracks = editor.timeline().tracks();
    tracks.get(rank % tracks.len().max(1)).map(Track::id)
}

/// Le clip que `pick` désigne, s'il y en a un sur la piste.
pub(super) fn picked(editor: &Editor, pick: Pick) -> Option<Clip> {
    let clips = editor.timeline().track(track_at(editor, pick.0)?)?.clips();
    clips.values().nth(pick.1 % clips.len().max(1)).cloned()
}

/// Le calque que `pick` désigne, s'il y en a un sur la piste.
fn picked_layer(editor: &Editor, pick: Pick) -> Option<TextLayer> {
    let track = editor.timeline().track(track_at(editor, pick.0)?)?;
    let count = track.layers().count();
    track.layers().nth(pick.1 % count.max(1)).cloned()
}

/// La piste du clip que `pick` désigne et la fin de ce clip.
fn cut_after(editor: &Editor, pick: Pick) -> Option<(TrackId, Timecode)> {
    let track = track_at(editor, pick.0)?;
    let end = picked(editor, pick)?.timeline_range().ok()?.end();
    Some((track, end))
}

/// Un clip neuf de `seconds` secondes de `media`, posé en `at`.
fn clip(editor: &mut Editor, media: &MediaRef, at: i64, seconds: i64) -> Result<Clip, Error> {
    let mut clip = seconds_at(editor, 0, seconds)?;
    clip.position = ticks(at)?;
    clip.media = media.id;
    Ok(clip)
}

/// Ce que le geste a rendu : tout refus est prévu par une règle et laisse
/// la timeline telle quelle, ce que l'appelant vérifie.
pub(super) type Played = Result<(), Error>;

/// Joue `draw` ; `Err` si le tirage lui-même ne se construit pas.
pub(super) fn play(editor: &mut Editor, media: &MediaRef, draw: Draw) -> Result<Played, Error> {
    let kinds = [
        TrackKind::Video,
        TrackKind::Audio,
        TrackKind::Text,
        TrackKind::Subtitle,
    ];
    Ok(match draw {
        Draw::AddTrack(kind) => editor.add_track(kinds[kind % 4], "piste").map(drop),
        Draw::RemoveTrack(rank) => {
            track_at(editor, rank).map(|id| editor.remove_track(id));
            Ok(())
        }
        Draw::Lock(rank, on) => {
            track_at(editor, rank).map_or(Ok(()), |id| editor.set_locked(id, on))
        }
        Draw::Mute(rank, on) => {
            track_at(editor, rank).map_or(Ok(()), |id| editor.set_muted(id, on))
        }
        Draw::Volume(rank, volume) => {
            track_at(editor, rank).map_or(Ok(()), |id| editor.set_volume(id, volume))
        }
        Draw::Rename(rank) => {
            track_at(editor, rank).map_or(Ok(()), |id| editor.rename_track(id, "renommée"))
        }
        Draw::AddClip(rank, at, seconds) => {
            let clip = clip(editor, media, at, seconds)?;
            track_at(editor, rank).map_or(Ok(()), |id| editor.add_clip(id, clip))
        }
        Draw::RemoveClip(pick) => {
            picked(editor, pick).map(|clip| editor.remove_clip(clip.id));
            Ok(())
        }
        Draw::Undo => editor.undo().map(drop),
        Draw::Redo => editor.redo().map(drop),
        edit => return play_edit(editor, media, edit),
    })
}

/// Joue un geste qui pose, scinde ou rogne.
fn play_edit(editor: &mut Editor, media: &MediaRef, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::Insert(rank, at, ripple_all_tracks) => {
            let clip = clip(editor, media, 0, 1)?;
            let Some(track) = track_at(editor, rank) else {
                return Ok(Ok(()));
            };
            let insertion = Insertion {
                track,
                at: ticks(at)?,
                ripple_all_tracks,
            };
            editor.insert(clip, insertion).map(drop)
        }
        Draw::Overwrite(rank, at, seconds) => {
            let clip = clip(editor, media, 0, seconds)?;
            track_at(editor, rank).map_or(Ok(()), |id| {
                editor.overwrite(id, ticks(at)?, clip).map(drop)
            })
        }
        Draw::Split(rank, at) => {
            track_at(editor, rank).map_or(Ok(()), |id| editor.split(id, ticks(at)?).map(drop))
        }
        Draw::Trim(pick, edge, delta, ripple) => {
            let trim = Trim {
                edge,
                delta: ticks(delta)?,
                mode: if ripple {
                    TrimMode::Ripple
                } else {
                    TrimMode::Plain
                },
            };
            picked(editor, pick).map_or(Ok(()), |clip| editor.trim(clip.id, trim, media))
        }
        other => return play_remove(editor, media, other),
    })
}

/// Joue un geste qui retire ou replace.
fn play_remove(editor: &mut Editor, media: &MediaRef, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::RippleDelete(pick) => {
            let Some((track, clip)) = track_at(editor, pick.0).zip(picked(editor, pick)) else {
                return Ok(Ok(()));
            };
            editor.ripple_delete(track, clip.id).map(drop)
        }
        Draw::Lift(rank, a, b) => {
            track_at(editor, rank).map_or(Ok(()), |id| editor.lift(id, between(a, b)?))
        }
        Draw::Extract(a, b) => editor.extract(between(a, b)?),
        Draw::Move(pick, to, at) => {
            let Some((clip, track)) = picked(editor, pick).zip(track_at(editor, to)) else {
                return Ok(Ok(()));
            };
            let to = Move {
                track,
                at: ticks(at)?,
            };
            editor.move_clip(clip.id, to, media)
        }
        Draw::Slip(pick, delta) => {
            picked(editor, pick).map_or(Ok(()), |clip| editor.slip(clip.id, ticks(delta)?, media))
        }
        Draw::Slide(pick, delta) => {
            let catalog: MediaCatalog = [*media].into_iter().collect();
            picked(editor, pick).map_or(Ok(()), |clip| {
                editor.slide(clip.id, ticks(delta)?, &catalog)
            })
        }
        other => return play_dress(editor, other),
    })
}

/// Joue un geste sur ce qui habille les pistes : liens, transitions.
fn play_dress(editor: &mut Editor, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::Link(picks) => {
            let ids: Vec<ClipId> = picks
                .iter()
                .filter_map(|&pick| picked(editor, pick))
                .map(|clip| clip.id)
                .collect();
            editor.link(&ids).map(drop)
        }
        Draw::Unlink(pick) => picked(editor, pick).map_or(Ok(()), |clip| editor.unlink(clip.id)),
        // La coupe visée est la fin du clip désigné : une transition ne se
        // pose que là où un clip finit et où le suivant commence.
        Draw::SetTransition(pick) => {
            let Some((track, cut)) = cut_after(editor, pick) else {
                return Ok(Ok(()));
            };
            editor.set_transition(track, cut, fade(1, 4)?).map(drop)
        }
        Draw::RemoveTransition(pick) => {
            cut_after(editor, pick).map(|(track, cut)| editor.remove_transition(track, cut));
            Ok(())
        }
        other => return play_playback(editor, other),
    })
}

/// Joue un geste sur la lecture d'un clip : l'activer, changer sa vitesse.
fn play_playback(editor: &mut Editor, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::Enable(pick, on) => {
            picked(editor, pick).map_or(Ok(()), |clip| editor.set_enabled(clip.id, on))
        }
        Draw::Speed(pick, (num, den)) => {
            let speed = Ratio::new(num, den)?;
            picked(editor, pick).map_or(Ok(()), |clip| editor.set_speed(clip.id, speed))
        }
        other => return play_layers(editor, other),
    })
}

/// Joue un geste sur les calques : poser, déplacer, retirer.
fn play_layers(editor: &mut Editor, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::AddLayer(rank, at, seconds) => {
            let layer = layer(editor, ticks(at)?, self::seconds(seconds)?)?;
            track_at(editor, rank).map_or(Ok(()), |id| editor.add_layer(id, layer))
        }
        // La plage neuve peut recouvrir l'ancienne, un voisin, ou rien.
        Draw::UpdateLayer(pick, at, seconds) => {
            let Some(mut moved) = picked_layer(editor, pick) else {
                return Ok(Ok(()));
            };
            moved.range = TimeRange::new(ticks(at)?, self::seconds(seconds)?)?;
            editor.update_layer(moved)
        }
        Draw::RemoveLayer(pick) => {
            picked_layer(editor, pick).map(|layer| editor.remove_layer(layer.id));
            Ok(())
        }
        other => return play_annotations(editor, other),
    })
}

/// Joue un geste sur les marqueurs et les régions.
fn play_annotations(editor: &mut Editor, draw: Draw) -> Result<Played, Error> {
    Ok(match draw {
        Draw::AddMarker(at) => {
            let marker = marker(editor, ticks(at)?)?;
            editor.add_marker(marker)
        }
        Draw::RemoveMarker(nth) => {
            let id = editor
                .timeline()
                .markers()
                .iter()
                .nth(nth)
                .map(|marker| marker.id);
            id.map(|id| editor.remove_marker(id));
            Ok(())
        }
        Draw::AddRegion(at, seconds) => {
            let region = region(editor, ticks(at)?, self::seconds(seconds)?)?;
            editor.add_region(region)
        }
        Draw::RemoveRegion(nth) => {
            let id = editor
                .timeline()
                .regions()
                .iter()
                .nth(nth)
                .map(|region| region.id);
            id.map(|id| editor.remove_region(id));
            Ok(())
        }
        other => return play_gesture(editor, other),
    })
}
