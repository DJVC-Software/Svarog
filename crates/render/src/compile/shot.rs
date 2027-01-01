//! Ce qu'un rendu prend de la timeline (SV-484) : la fenêtre, le script
//! incrusté, et les pistes que son mélange garde.
//!
//! **Taire une piste au rendu n'est pas la rendre muette.** Une piste
//! muette du projet est un trou, image comprise (`track.rs`, `clip_at`) ;
//! une piste tue ici garde son image et quitte le seul mélange. Elle
//! reste aussi ce sous quoi une autre baisse (`duck.rs`) : couper la voix
//! d'un export ne fait pas remonter la musique pendant les répliques, et
//! les pistes séparées, additionnées, redonnent ainsi le mélange entier.
//!
//! **Une piste guide n'entre dans aucun rendu** (SV-485) : ni au mélange,
//! ni sous ce qui baisse, ni aux pistes séparées, ni à la mesure du
//! master. Seule la lecture de la fenêtre la fait entendre
//! ([`Shot::audition`]).
//!
//! La timeline n'est jamais copiée ni réécrite : le projet, et le muet
//! que la fenêtre montre sur chaque piste, restent ce qu'ils sont.

use std::path::Path;

use svarog_timeline::{TimeRange, Timecode, Timeline, Track, TrackId};

use crate::domain::{Error, check_range, overflow};
use crate::graph::FilterGraph;

use super::compose::Ground;
use super::transitions::{self, Planning};
use super::video::Overlays;
use super::{Assets, Builder, text, track, window};

/// Ce qu'un rendu prend de la timeline.
#[derive(Debug, Clone, Copy)]
pub struct Shot<'a> {
    /// La fenêtre à rendre plutôt que le tout (SV-081).
    pub range: Option<TimeRange>,
    /// Le script ASS à incruster sur l'image montée, s'il y en a un.
    pub burn_in: Option<&'a Path>,
    /// Les pistes que le mélange garde.
    pub mixing: Mixing<'a>,
    /// Vrai pour le son d'une lecture : les pistes guide y entrent comme
    /// les autres. Faux partout ailleurs, et d'abord à l'export.
    pub audition: bool,
    /// Vrai pour un rendu qui garde l'alpha (SV-525, le pré-rendu d'un
    /// bloc imbriqué) : ce que la piste du fond ne couvre pas est
    /// transparent, et non noir, pour que le bloc laisse voir ce qui est
    /// sous lui. Faux partout ailleurs.
    pub clear: bool,
}

/// Les pistes que le mélange garde, parmi celles qu'on entend.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Mixing<'a> {
    /// Toutes celles qu'on entend.
    Heard,
    /// Toutes, sauf celles-ci : un export sans musique.
    Without(&'a [TrackId]),
    /// Celle-ci seule : une piste séparée.
    Only(TrackId),
}

impl Mixing<'_> {
    /// Vrai si le mélange garde `track`.
    fn keeps(self, track: &Track) -> bool {
        match self {
            Self::Heard => true,
            Self::Without(silenced) => !silenced.contains(&track.id()),
            Self::Only(kept) => track.id() == kept,
        }
    }
}

/// Le graphe de filtres de `timeline` tel que `shot` le prend, ses
/// fichiers lus dans `assets`.
///
/// Le graphe est celui de [`compile()`](super::compile()), à ceci près
/// que seules les pistes que `shot.mixing` garde entrent au mélange ; sans
/// aucune, la sortie audio est du silence.
///
/// # Errors
///
/// Ceux de [`compile()`](super::compile()), dans le même ordre.
pub fn compile_shot(
    timeline: &Timeline,
    assets: Assets<'_>,
    shot: Shot<'_>,
) -> Result<FilterGraph, Error> {
    let Shot { range, burn_in, .. } = shot;
    let duration = timeline.duration();
    if duration.num() == 0 {
        return Err(Error::EmptyTimeline);
    }
    if let Some(window) = range {
        check_range(window, duration, timeline.settings().frame_rate())?;
    }
    let videos = track::video_tracks(timeline)?;
    let segments = timeline.segments().map_err(overflow)?;
    let plan = transitions::plan(
        timeline,
        Planning {
            pieces: window::pieces(&segments, range)?,
            rendered: window::rendered(range, duration)?,
            whole: window::rendered(None, duration)?,
            rate: timeline.settings().frame_rate(),
            media: assets.media,
        },
    )?;
    let overlays = Overlays {
        layers: text::layers(timeline, range)?,
        burn_in,
        origin: range.map_or(Timecode::ZERO, |window| window.start()),
    };
    let mut builder = Builder::new(timeline.settings(), assets);
    builder.base = Ground::under(shot.clear);
    let sources = builder.picture(&videos, &plan, &overlays)?;
    let heard: Vec<&Track> = track::sounding(timeline, assets.media, &plan.pieces)?
        .into_iter()
        .filter(|track| shot.audition || !track.guide)
        .collect();
    let mixed: Vec<&Track> = heard
        .iter()
        .copied()
        .filter(|track| shot.mixing.keeps(track))
        .collect();
    builder.audio((&mixed, &heard), &sources, &plan)?;
    Ok(builder.graph)
}
