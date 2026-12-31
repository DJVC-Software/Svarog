//! La trame, invariant de la timeline : chaque borne de clip et de calque
//! est un multiple de `1/frame_rate` (SV-266).
//!
//! **Pourquoi un refus, et non un calage ni une quantification au rendu.**
//! Une borne hors trame ne se rend pas juste : le compilateur donne à
//! chaque branche un nombre entier de trames, et ce qui dépasse monte à la
//! trame pleine, branche par branche. Mesuré sur ffmpeg 9.0.1 avec le
//! graphe que `render/src/compile` écrit : à 25 i/s, une coupe à la
//! demi-seconde — 12,5 trames — coûte **une trame par branche**, quatre
//! morceaux d'une demi-seconde rendant 52 trames pour 50 ; et une fenêtre
//! de 2 s faite de quatre trous de 0,017 s et de quatre morceaux de
//! 0,483 s rend **53 trames, 2,120000 s**, quand le son en reçoit
//! exactement 2. Le domaine refuse donc ce qu'aucun rendu ne saurait
//! honorer, plutôt que de le laisser glisser.
//!
//! C'est aussi ce que SV-081 a déjà tranché un cran au-dessus : un début
//! d'intervalle hors trame est refusé — `Error::RangeOffFrame`,
//! `render/src/domain/range.rs` — et le refus porte la trame précédente
//! pour être réparable. Caler ici répondrait l'inverse à la même question
//! dans le même code.
//!
//! **Où la règle est.** À l'entrée de chaque opération publique qui reçoit
//! un instant, un écart ou un intervalle — poser, insérer, recouvrir,
//! scinder, rogner, déplacer, glisser, retirer un intervalle, remplacer un
//! calque —, avant que rien ne soit écrit. Pas à l'écriture d'un clip
//! ([`Timeline::place`](Timeline::place)) : une opération composée écrit
//! plusieurs clips, et un contrôle au milieu de son plan la ferait échouer
//! après avoir écrit. Celles qui ne touchent qu'à la source — glisser la
//! source d'un clip — ne déplacent aucune borne de piste et ne contrôlent
//! rien ; un calque remplacé sans que sa plage change non plus. Changer
//! la vitesse d'un clip déplace sa fin sans recevoir d'instant : c'est
//! l'écart de la fin qui est jugé, comme celui d'un rognage (`playback`).
//!
//! **Où la règle n'est pas.** Ni dans
//! [`check_placement`](Timeline::check_placement), ni dans
//! [`check_invariants`](Timeline::check_invariants) : chaque écriture les
//! rejoue en `debug_assert`, et un projet écrit avant ce ticket
//! paniquerait en build debug à la première opération. Un tel projet se
//! relit à l'identique ; [`Timeline::validate`] le nomme
//! ([`ViolationKind::OffFrame`]), et l'agent le répare en déplaçant ce qui
//! est hors trame — ce que les gardes d'écriture lui font poser juste.
//!
//! **La cadence ne change jamais après coup** : `TimelineSettings` n'a
//! aucun mutateur, et [`Timeline::settings`] en rend une copie. L'invariant
//! ne peut donc pas être rompu par un réglage ; le jour où une opération
//! changera la cadence, elle aura à choisir entre nommer la première borne
//! qui sortirait de la grille et rendre la liste des calages. Sans
//! l'invariant, ce serait un accident silencieux.

#[cfg(test)]
mod tests;

use crate::error::{Error, GridError};
use crate::frame_rate::FrameRate;
use crate::ids::LayerId;
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::track::Track;
use crate::violation::{Violation, ViolationKind};

impl Timeline {
    /// Refuse `at` s'il ne tombe pas sur une trame de la timeline.
    ///
    /// # Errors
    ///
    /// [`GridError::OffFrame`] si `at` est entre deux trames, portant
    /// celle qui le contient et la cadence ; [`Error::Overflow`] si le
    /// numéro de trame sort de `i64`.
    pub(crate) fn on_grid(&self, at: Timecode) -> Result<(), Error> {
        judge(at, self.settings.frame_rate())
    }

    /// Refuse `range` si l'une de ses deux bornes n'est pas sur une trame.
    ///
    /// # Errors
    ///
    /// Celles d'[`Timeline::on_grid`], la borne de début d'abord.
    pub(super) fn range_on_grid(&self, range: TimeRange) -> Result<(), Error> {
        self.on_grid(range.start())?;
        self.on_grid(range.end())
    }

    /// [`ViolationKind::OffFrame`] pour chaque borne de clip et de calque
    /// qui tombe entre deux trames, piste par piste dans l'ordre
    /// d'empilement.
    ///
    /// Une borne dont le numéro de trame déborde n'est pas rapportée : le
    /// rapport est un constat, et il n'aurait pas de trame à nommer.
    pub(super) fn frame_violations(&self, into: &mut Vec<Violation>) {
        let rate = self.settings.frame_rate();
        for track in &self.tracks {
            clip_frames(track, rate, into);
            layer_frames(track, rate, into);
        }
    }
}

/// Les bornes hors trame des clips de `track` : leur position, et la fin
/// que leur source et leur vitesse donnent.
fn clip_frames(track: &Track, rate: FrameRate, into: &mut Vec<Violation>) {
    for clip in track.clips().values() {
        let end = clip.timeline_range().map(|range| range.end()).ok();
        for at in [Some(clip.position), end].into_iter().flatten() {
            if let Some(kind) = off_frame(at, rate, None) {
                into.push(Violation {
                    track: Some(track.id()),
                    clips: vec![clip.id],
                    kind,
                });
            }
        }
    }
}

/// Les bornes hors trame des calques de `track`, chacune nommant **son**
/// calque : sans lui, l'agent sait qu'une borne est à déplacer sans savoir
/// laquelle, là où `LayerOverlap` et `DuplicateLayerId` en nomment un.
fn layer_frames(track: &Track, rate: FrameRate, into: &mut Vec<Violation>) {
    for layer in track.layers() {
        for at in [layer.range.start(), layer.range.end()] {
            if let Some(kind) = off_frame(at, rate, Some(layer.id)) {
                into.push(Violation {
                    track: Some(track.id()),
                    clips: Vec::new(),
                    kind,
                });
            }
        }
    }
}

/// Ce que `at` viole, s'il est entre deux trames ; `layer` le situe quand
/// la borne est celle d'un calque.
fn off_frame(at: Timecode, rate: FrameRate, layer: Option<LayerId>) -> Option<ViolationKind> {
    match judge(at, rate) {
        Err(Error::Grid(GridError::OffFrame { frame, .. })) => Some(ViolationKind::OffFrame {
            at,
            frame,
            rate,
            layer,
        }),
        _ => None,
    }
}

/// Le seul juge : [`Timecode::frames_at`] refuse,
/// [`Timecode::frame_containing`] nomme la réparation.
///
/// La trame **contenante**, jamais la plus proche : la plus proche
/// allongerait le montage une fois sur deux, et ce ticket est celui qui
/// doit rendre 2,00 s pour 2 s demandées.
fn judge(at: Timecode, rate: FrameRate) -> Result<(), Error> {
    match at.frames_at(rate) {
        Ok(_) => Ok(()),
        Err(Error::Grid(GridError::Precision { .. })) => {
            let frame = Timecode::from_frames(at.frame_containing(rate)?, rate)?;
            Err(GridError::OffFrame { at, frame, rate }.into())
        }
        // `frames_at` ne rend que ces deux règles, et un débordement n'est
        // pas une borne hors trame : il remonte tel quel.
        Err(other) => Err(other),
    }
}
