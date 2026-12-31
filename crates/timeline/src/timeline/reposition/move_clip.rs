//! Déplacer un clip : le poser à un autre instant, sur sa piste ou sur une
//! autre, sans rien bouger d'autre.
//!
//! C'est un retrait suivi d'une pose, par les écritures de `clips`, qui
//! tiennent l'index par identifiant. Le clip quitte sa place avec les
//! transitions de ses deux coupes, qui reliaient deux clips qui ne se
//! touchent plus — comme au retrait d'un clip —, et arrive en `at` sur la
//! piste visée, où un clip sur le chemin refuse : sans ripple, rien ne
//! bouge pour lui faire place. Une piste typée ne reçoit que ce qu'elle
//! joue, et le domaine ne connaît pas le média du clip : l'appelant le
//! passe, et la nature de la piste d'arrivée se juge contre lui — `Video`
//! joue un média qui a une image, `Audio` un média qui a du son ;
//! `Subtitle` et `Text` ne jouent aucun média, elles portent des
//! sous-titres et des calques. Sur sa propre piste, le clip y est déjà :
//! la nature n'est pas jugée. Un clip lié (`links`) emmène ses membres du
//! même écart, chacun sur sa piste ; seul le clip nommé change de piste,
//! et pas pour celle d'un membre. Tout est jugé avant la première
//! écriture ; rien n'est écrit sur refus, et le refus d'un autre membre
//! que le clip nommé arrive enveloppé (`links::propagated`).

use std::collections::BTreeMap;

use crate::catalog::MediaLookup;
use crate::clip::Clip;
use crate::error::{Error, LinkError};
use crate::ids::ClipId;
use crate::media_ref::MediaRef;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Located;
use crate::timeline::links::propagated;
use crate::timeline::reposition::Move;
use crate::track::{Track, TrackKind};

#[cfg(test)]
mod tests;

impl Timeline {
    /// Pose le clip `clip` en `at` sur la piste `track` de `to`, la sienne
    /// ou une autre, sans rien bouger d'autre. `media` donne le média du
    /// clip, que la timeline ne garde pas — il dit ce que la piste
    /// d'arrivée peut jouer — : le sien ([`MediaRef`]), ou un
    /// [`MediaCatalog`](crate::MediaCatalog).
    ///
    /// La source, la durée et la vitesse ne changent pas. Les transitions
    /// des deux coupes du clip sont retirées, comme au retrait d'un clip :
    /// ses voisins d'avant ne le touchent plus, et une coupe neuve à
    /// l'arrivée n'en porte pas. Un déplacement vers sa propre place ne
    /// change rien. Un clip lié emmène ses membres du même écart, chacun
    /// sur sa piste.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet identifiant ;
    /// [`Error::TrackLocked`] si sa piste, la piste visée ou celle d'un
    /// membre est verrouillée ; [`Error::UnknownTrack`] si aucune piste ne
    /// porte l'identifiant visé ; [`Error::WrongMedia`] si le média reçu
    /// n'est pas le sien, [`Error::UnknownMedia`] si le catalogue ne le
    /// porte pas ; [`Error::WrongTrackKind`] si la piste visée est une
    /// autre piste et que sa nature ne joue pas ce média, `expected` étant
    /// celle qui le jouerait — `Video` s'il a une image, `Audio` sinon ;
    /// [`LinkError::SameTrackLink`] si la piste visée est celle d'un
    /// membre ; [`Error::Overflow`] si le clip posé en `at`, ou un membre
    /// déplacé d'autant, sort de l'étendue de [`Timecode`](crate::Timecode) ;
    /// [`Error::Collision`] si un autre clip de la piste visée, ou de celle
    /// d'un membre, partage un instant avec lui. Le refus d'un membre — son
    /// verrou, son débordement, son voisin — arrive dans
    /// [`LinkError::LinkFailed`], qui le nomme. Rien n'est écrit sur
    /// refus, sur aucun membre.
    pub fn move_clip(
        &mut self,
        clip: ClipId,
        to: Move,
        media: &impl MediaLookup,
    ) -> Result<(), Error> {
        self.on_grid(to.at)?;
        let Located { rank: from, whole } = self.located(clip)?;
        let rank = self
            .position_of(to.track)
            .ok_or(Error::UnknownTrack { track: to.track })?;
        if self.tracks[rank].locked {
            return Err(Error::TrackLocked { track: to.track });
        }
        let media = media.media_of(&whole)?;
        if rank == from && to.at == whole.position {
            return Ok(());
        }
        if rank != from {
            check_kind(&self.tracks[rank], media)?;
        }
        let moves = self.plan_moves(&whole, (rank, to.at))?;
        for (rank, moved) in &moves {
            propagated(clip, moved.id, self.room_for(*rank, moved))?;
        }
        for (rank, moved) in moves {
            self.take_clip(moved.id)
                .ok_or(Error::ClipIndexMismatch { clip: moved.id })?;
            self.place(self.tracks[rank].id(), moved)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Où chaque clip que le déplacement touche se pose : `whole` en
    /// `to`, la piste par son rang, et chacun de ses membres sur sa
    /// piste, décalé du même écart.
    ///
    /// # Errors
    ///
    /// Dans [`LinkError::LinkFailed`], [`Error::TrackLocked`] si la piste
    /// d'un membre est verrouillée ; [`LinkError::SameTrackLink`] si
    /// `whole` arrive sur la piste d'un membre ; [`Error::Overflow`] si
    /// l'écart sort de l'étendue de [`Timecode`](crate::Timecode) et, dans
    /// [`LinkError::LinkFailed`], si la position décalée d'un membre en
    /// sort.
    fn plan_moves(&self, whole: &Clip, to: (usize, Timecode)) -> Result<Moves, Error> {
        let (rank, at) = to;
        let mut moves = vec![(
            rank,
            Clip {
                position: at,
                ..whole.clone()
            },
        )];
        let mut tracks: BTreeMap<usize, ClipId> = [(rank, whole.id)].into();
        for member in self.members_of(whole.id) {
            if member == whole.id {
                continue;
            }
            let Located { rank, whole: kept } = propagated(whole.id, member, self.located(member))?;
            if let Some(&a) = tracks.get(&rank) {
                return Err(LinkError::SameTrackLink {
                    track: self.tracks[rank].id(),
                    a,
                    b: member,
                }
                .into());
            }
            tracks.insert(rank, member);
            let delta = at.checked_sub(whole.position)?;
            let position = propagated(whole.id, member, kept.position.checked_add(delta))?;
            moves.push((rank, Clip { position, ..kept }));
        }
        Ok(moves)
    }

    /// La piste de rang `rank` a la place de `moved` : aucun autre clip n'y
    /// partage un instant avec lui.
    ///
    /// # Errors
    ///
    /// [`Error::Collision`] avec le clip qui bloque ; [`Error::Overflow`]
    /// si la fin de `moved` sort de l'étendue de [`Timecode`](crate::Timecode).
    fn room_for(&self, rank: usize, moved: &Clip) -> Result<(), Error> {
        let played = moved.timeline_range()?;
        match self.tracks[rank].blocking(played, moved.id) {
            Some(with) => Err(Error::Collision {
                clip: moved.id,
                with,
            }),
            None => Ok(()),
        }
    }
}

/// Les clips à poser, chacun avec le rang de sa piste d'arrivée.
type Moves = Vec<(usize, Clip)>;

/// La piste joue `media` : une image sur `Video`, du son sur `Audio`, rien
/// sur `Subtitle` ni `Text`, qui ne portent pas de média.
///
/// # Errors
///
/// [`Error::WrongTrackKind`] sinon, `expected` étant la nature qui
/// jouerait le média.
fn check_kind(track: &Track, media: &MediaRef) -> Result<(), Error> {
    let plays = match track.kind() {
        TrackKind::Video => media.has_video,
        TrackKind::Audio => media.audio_channels > 0,
        TrackKind::Subtitle | TrackKind::Text => false,
    };
    if plays {
        return Ok(());
    }
    Err(Error::WrongTrackKind {
        track: track.id(),
        kind: track.kind(),
        expected: if media.has_video {
            TrackKind::Video
        } else {
            TrackKind::Audio
        },
    })
}
