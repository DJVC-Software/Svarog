//! Scinder un clip à un instant : deux clips contigus qui jouent, bout à
//! bout, exactement la source du clip scindé.
//!
//! La piste désigne le clip que l'instant traverse
//! ([`Track::clip_around`]) et la géométrie est celle de
//! [`Clip::split_at`] : la source se coupe à la vitesse près, en rationnel
//! exact. Ici, l'état : la moitié gauche garde l'identifiant du clip, la
//! droite en reçoit un neuf du générateur de la timeline, et l'opération se
//! compose du retrait et des deux poses de `clips`, qui tiennent l'index par
//! identifiant. Le retrait emporte les transitions des deux coupes du clip ;
//! la scission les repose telles quelles sur leurs coupes d'origine, si
//! chacune tient encore dans sa moitié ([`Track::transition_kept`]), et la
//! coupe nouvelle n'en porte pas. Un clip lié (`links`) se scinde avec ses
//! membres, au même instant, chacun sur sa piste : tout est jugé (`plan`)
//! avant la première écriture, rien n'est écrit sur refus, le refus d'un
//! autre membre que le clip scindé arrive enveloppé (`links::propagated`),
//! et les moitiés droites forment un groupe neuf. Le pas d'un ripple
//! (`shift`) scinde le seul clip que l'instant traverse sur la piste
//! reculée ([`Timeline::split_alone`]) : une insertion ne se propage pas.

use std::collections::BTreeSet;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Located;
use crate::timeline::links::propagated;
use crate::track::{Kept, Track, stored_range};

#[cfg(test)]
mod tests;

/// Ce qu'une scission écrira sur une piste : les deux moitiés du clip,
/// la droite encore sous son identifiant, et les transitions à reposer
/// sur leurs coupes d'origine.
#[derive(Clone)]
struct Plan {
    rank: usize,
    left: Clip,
    right: Clip,
    kept: [Kept; 2],
}

impl Timeline {
    /// Scinde le clip qui joue en `at` sur la piste `track` en deux clips
    /// contigus, `[position, at)` et `[at, fin)`, et rend leurs identifiants
    /// dans cet ordre : le premier est celui du clip scindé, le second est
    /// neuf.
    ///
    /// Les sources des deux moitiés se recomposent exactement en celle du
    /// clip, dont elles gardent la vitesse. Une transition posée sur l'une
    /// des deux coupes du clip y reste ; la coupe nouvelle, en `at`, n'en
    /// porte pas. Un clip lié se scinde avec ses membres, chacun sur sa
    /// piste, au même instant : les moitiés gauches gardent le groupe, les
    /// droites en forment un neuf.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::NoClipAt`] si aucun clip ne joue en `at` — sur la piste
    /// nommée ou, pour un membre, sur la sienne ; [`Error::AtBoundary`] si
    /// `at` est le début ou la fin d'un clip, où une moitié serait vide ;
    /// [`Error::TransitionTooLong`] si une transition posée sur une coupe
    /// du clip dure plus que la moitié qui la garderait : elle n'est ni
    /// raccourcie ni retirée en silence ; [`Error::Overflow`] si l'instant
    /// de coupe dans la source sort de l'étendue de [`Timecode`] ;
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants. Le refus
    /// d'un autre membre que le clip scindé arrive dans
    /// [`LinkError::LinkFailed`](crate::LinkError::LinkFailed), qui le
    /// nomme. Rien n'est écrit sur refus, sur aucun membre.
    pub fn split(&mut self, track: TrackId, at: Timecode) -> Result<(ClipId, ClipId), Error> {
        self.on_grid(at)?;
        let rank = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        let whole = self.tracks[rank].clip_around(at)?.clone();
        let members = self.members_of(whole.id);
        let mut plans = Vec::with_capacity(members.len());
        for member in members {
            plans.push(propagated(whole.id, member, self.plan_split(member, at))?);
        }
        for plan in &mut plans {
            plan.right.id = self.ids.fresh()?;
        }
        let rights: BTreeSet<ClipId> = plans.iter().map(|plan| plan.right.id).collect();
        let Some(named) = plans.iter().find(|plan| plan.left.id == whole.id) else {
            // `members_of` rend le clip lui-même, seul ou parmi les siens,
            // et chaque plan garde son identifiant à gauche.
            unreachable!("le clip scindé est parmi ses membres")
        };
        let named = named.right.id;
        for plan in &plans {
            self.apply_split(plan)?;
        }
        if rights.len() > 1 {
            self.link_halves(rights)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok((whole.id, named))
    }

    /// Scinde le clip que `at` traverse sur la piste de rang `rank`, lui
    /// seul : le pas d'un ripple, qui ne se propage pas à ses membres.
    ///
    /// # Errors
    ///
    /// Ceux de [`Timeline::split`], hors [`Error::UnknownTrack`].
    pub(super) fn split_alone(&mut self, rank: usize, at: Timecode) -> Result<(), Error> {
        let whole = self.tracks[rank].clip_around(at)?.clone();
        let mut plan = self.plan_split(whole.id, at)?;
        plan.right.id = self.ids.fresh()?;
        self.apply_split(&plan)
    }

    /// La piste `track` est-elle à couper en `at` : un clip y traverse-t-il
    /// l'instant, sans y commencer ni y finir. C'est ce qu'une coupe de
    /// plusieurs pistes ([`Editor::split_all`](crate::Editor::split_all))
    /// demande à chacune avant de la couper, une piste où rien ne traverse
    /// l'instant n'ayant rien à couper. La piste est jugée quand même, son
    /// verrou compris ; l'instant l'a été à l'entrée du geste, une fois pour
    /// toutes ses pistes.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si elle est verrouillée, qu'il y ait ou non
    /// de quoi y couper, comme [`Timeline::lift`] — ce que
    /// [`Timeline::split`] ne juge pas.
    pub(crate) fn to_cut(&self, track: TrackId, at: Timecode) -> Result<bool, Error> {
        let found = self.track(track).ok_or(Error::UnknownTrack { track })?;
        if found.locked {
            return Err(Error::TrackLocked { track });
        }
        Ok(found.clip_around(at).is_ok())
    }

    /// Juge la scission de `clip` en `at` sur sa piste, sans rien écrire.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet identifiant ;
    /// [`Error::NoClipAt`] sur sa piste si `at` est hors du clip,
    /// [`Error::AtBoundary`] sur une de ses bornes ;
    /// [`Error::TransitionTooLong`], [`Error::Overflow`] comme pour
    /// [`Timeline::split`].
    fn plan_split(&self, clip: ClipId, at: Timecode) -> Result<Plan, Error> {
        let Located { rank, whole } = self.placed_clip(clip)?;
        let track = &self.tracks[rank];
        let (left, right) = whole
            .split_at(at)?
            .ok_or_else(|| not_inside(track, &whole, at))?;
        let kept = kept_transitions(track, &(left.clone(), right.clone()))?;
        Ok(Plan {
            rank,
            left,
            right,
            kept,
        })
    }

    /// Écrit ce que [`Timeline::plan_split`] a jugé : le clip ôté, les deux
    /// moitiés posées, les transitions reposées.
    ///
    /// # Errors
    ///
    /// Ce qui a été jugé avant, et qui ne se produit donc plus.
    fn apply_split(&mut self, plan: &Plan) -> Result<(), Error> {
        let Plan {
            rank,
            left,
            right,
            kept,
        } = plan.clone();
        let track = self.tracks[rank].id();
        // Le clip est sur la piste : l'index le connaît, sauf s'il a été
        // écrit hors des opérations.
        self.take_clip(left.id)
            .ok_or(Error::ClipIndexMismatch { clip: left.id })?;
        self.place(track, left)?;
        self.place(track, right)?;
        for (cut, transition) in kept.into_iter().flatten() {
            self.tracks[rank].set_transition(cut, transition)?;
        }
        Ok(())
    }
}

/// Pourquoi `at` ne scinde pas `whole` : c'est une de ses bornes, ou il
/// est hors du clip — sur la piste d'un membre lié, aucun clip du groupe
/// n'y joue.
fn not_inside(track: &Track, whole: &Clip, at: Timecode) -> Error {
    let range = stored_range(whole);
    if range.start() == at || range.end() == at {
        Error::AtBoundary { clip: whole.id, at }
    } else {
        Error::NoClipAt {
            track: track.id(),
            at,
        }
    }
}

/// Les transitions des deux coupes du clip, à reposer après la scission en
/// `halves` : celle de son début revient à la moitié gauche, celle de sa
/// fin à la droite, et chacune doit tenir dans la sienne.
pub(super) fn kept_transitions(track: &Track, halves: &(Clip, Clip)) -> Result<[Kept; 2], Error> {
    let (left, right) = (halves.0.timeline_range()?, halves.1.timeline_range()?);
    Ok([
        track.transition_kept(left.start(), left.duration())?,
        track.transition_kept(right.end(), right.duration())?,
    ])
}
