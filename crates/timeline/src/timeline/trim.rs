//! Rogner un clip : déplacer son point d'entrée ou de sortie, sans toucher
//! aux voisins ou en décalant ce qui suit de ce que le clip gagne ou perd.
//!
//! La géométrie est celle de [`Clip::trimmed`] : la borne se déplace de
//! `delta` sur la piste, la source suit à la vitesse près et reste dans le
//! média, que l'appelant passe ([`Error::SourceExhausted`]). Sans ripple
//! (`Plain`), c'est tout : la borne seule bouge — un `In` déplace la
//! position, un `Out` la fin — et un voisin sur le chemin refuse
//! ([`Error::Collision`]). Avec ripple, le clip garde sa position, seule
//! sa durée change, et tout ce qui commence à son ancienne fin ou après
//! suit du même écart — clips, transitions de leurs coupes, calques —, par
//! les pas des autres ripples (`follow`) : le recul de `insert` si le clip
//! s'allonge, la fermeture d'un trou de `remove` s'il raccourcit. Sur sa
//! piste seulement : là, le clip rogné libère ou prend exactement l'écart,
//! et ce qui avance ne rattrape aucun clip ; sur une autre piste, rien ne
//! libère la place, et il faudrait la prouver clip par clip. Ici, l'état :
//! ce que `plan` a jugé — le clip rogné, le voisin qui bloque, les
//! transitions qui survivent (`transitions`), ce que fait ce qui suit —,
//! écrit par le retrait et la pose de `clips`, le pas de `follow` et la
//! repose des transitions. Un clip lié (`links`) se rogne avec ses
//! membres, de la même borne et du même écart, chacun sur sa piste, son
//! média lu là où l'appelant le donne ([`MediaLookup`]). Tout est jugé
//! avant la première écriture, membre par membre sur l'état d'avant ;
//! rien n'est écrit sur refus, et le refus d'un autre membre que le clip
//! nommé arrive enveloppé (`links::propagated`). La propriété — aucun
//! chevauchement, rien d'autre ne bouge sans ripple, ce qui suit bouge
//! d'autant avec — se tient sous `proptest` (`property`).

use crate::catalog::MediaLookup;
use crate::error::Error;
use crate::ids::ClipId;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Located;
use crate::timeline::links::propagated;
use crate::trim::Edge;

use self::plan::{Plan, plan};

mod follow;
mod plan;
#[cfg(test)]
mod property;
#[cfg(test)]
mod tests;
mod transitions;

/// Ce que le rognage fait du reste de la piste.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum TrimMode {
    /// La borne seule bouge ; les voisins restent, et bloquent une borne
    /// étendue jusqu'à eux.
    Plain,
    /// Le clip garde sa position ; ce qui suit recule ou avance de ce
    /// qu'il gagne ou perd.
    Ripple,
}

/// Quelle borne déplacer, de combien, et ce que fait le reste de la
/// piste. Une structure et non trois paramètres : avec le clip,
/// l'opération en aurait cinq, `self` compris, et `clippy.toml` en admet
/// quatre (docs/INGENIERIE.md § 3.2).
///
/// ```
/// use std::num::NonZeroU32;
///
/// use svarog_timeline::{
///     Clip, Edge, Error, FrameRate, MediaRef, TimeRange, Timecode, Timeline, TimelineSettings,
///     TrackKind, Trim, TrimMode,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
/// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
/// let mut timeline = Timeline::new(settings);
/// let video = timeline.add_track(TrackKind::Video, "V1")?;
/// let media = MediaRef {
///     id: timeline.fresh()?,
///     duration: Timecode::new(10, 1)?,
///     has_video: true,
///     audio_channels: 0,
///     frame_rate: Some(FrameRate::FPS_25),
/// };
/// // [0, 4) joue les secondes 0 à 4 du média, [4, 7) les secondes 5 à 8.
/// let zero = Timecode::new(0, 1)?;
/// let head = TimeRange::new(zero, Timecode::new(4, 1)?)?;
/// let later = TimeRange::new(Timecode::new(5, 1)?, Timecode::new(3, 1)?)?;
/// let first = Clip::new(timeline.fresh()?, &media, head, zero)?;
/// let second = Clip::new(timeline.fresh()?, &media, later, head.end())?;
/// timeline.add_clip(video, first.clone())?;
/// timeline.add_clip(video, second.clone())?;
/// // Sans ripple, l'entrée du premier recule d'une seconde : un trou
/// // s'ouvre, la source avance d'autant, rien d'autre ne bouge.
/// let one = Timecode::new(1, 1)?;
/// let later_in = Trim { edge: Edge::In, delta: one, mode: TrimMode::Plain };
/// timeline.trim(first.id, later_in, &media)?;
/// assert_eq!(timeline.gaps(video)?, [TimeRange::new(zero, one)?]);
/// assert_eq!(timeline.duration(), Timecode::new(7, 1)?);
/// // Avec ripple, la sortie du premier avance d'une seconde : le second
/// // suit, et la timeline raccourcit d'autant.
/// let back = Timecode::new(-1, 1)?;
/// let earlier_out = Trim { edge: Edge::Out, delta: back, mode: TrimMode::Ripple };
/// timeline.trim(first.id, earlier_out, &media)?;
/// assert_eq!(timeline.duration(), Timecode::new(6, 1)?);
/// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
/// assert_eq!(track.clip_at(Timecode::new(3, 1)?).map(|clip| clip.id), Some(second.id));
/// // Sans ripple, une borne étendue jusque dans un voisin est refusée.
/// let earlier_in = Trim { edge: Edge::In, delta: back, mode: TrimMode::Plain };
/// let refused = timeline.trim(second.id, earlier_in, &media);
/// assert!(matches!(refused, Err(Error::Collision { .. })));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Trim {
    /// Borne déplacée.
    pub edge: Edge,
    /// De combien elle se déplace sur la piste : positif vers la fin,
    /// négatif vers le début. Un `In` positif ou un `Out` négatif
    /// raccourcissent le clip, l'inverse l'allonge ; zéro ne change rien.
    pub delta: Timecode,
    /// Ce que fait le reste de la piste.
    pub mode: TrimMode,
}

impl Timeline {
    /// Déplace la borne `edge` du clip `clip` de `delta` sur sa piste,
    /// sans rien bouger d'autre (`Plain`) ou en décalant ce qui suit
    /// (`Ripple`). `media` donne le média du clip, que la timeline ne
    /// garde pas — sa durée borne la source — : le sien
    /// ([`MediaRef`](crate::MediaRef)), ou un
    /// [`MediaCatalog`](crate::MediaCatalog) quand le clip est lié à des
    /// clips d'autres médias.
    ///
    /// La source suit à la vitesse près, en rationnel exact, comme pour
    /// [`Timeline::split`] : ce qui reste du clip joue la même trame de la
    /// même source. Sans ripple, un `In` déplace la position, un `Out` la fin,
    /// et rien d'autre ne bouge. Avec ripple, la position ne change pas,
    /// la durée si, et tout ce qui commence à l'ancienne fin du clip ou
    /// après — clips, calques, transitions de leurs coupes — suit du même
    /// écart, sur cette piste seulement ; les marqueurs et les régions ne
    /// bougent jamais.
    ///
    /// Avec ripple, un clip qui raccourcit libère `[nouvelle fin, ancienne
    /// fin)`, refermé comme par [`Timeline::ripple_delete`] : un calque
    /// entièrement dedans part, un calque qu'une borne traverse reste.
    ///
    /// Une coupe du clip qui disparaît — sans ripple, celle de la borne
    /// déplacée — emporte sa transition, comme au retrait d'un clip. Une
    /// coupe qui reste, ou qui suit ce qui recule, garde la sienne si
    /// elle tient encore dans le clip rogné ; sinon refus, elle n'est ni
    /// raccourcie ni retirée en silence, comme pour [`Timeline::split`].
    /// Un `delta` nul ne change rien. Un clip lié se rogne avec ses
    /// membres, même borne, même écart, même mode, chacun sur sa piste.
    ///
    /// # Errors
    ///
    /// Pour le clip, puis pour chaque membre dans
    /// [`LinkError::LinkFailed`](crate::LinkError::LinkFailed), qui le
    /// nomme : [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée ;
    /// [`Error::WrongMedia`] si le média reçu n'est pas le sien,
    /// [`Error::UnknownMedia`] si le catalogue ne le porte pas ;
    /// [`Error::EmptyRange`] si la borne déplacée atteindrait l'autre, ne
    /// laissant rien du clip ; [`Error::SourceExhausted`] si la source
    /// rognée commencerait avant zéro ou finirait après la durée du média ;
    /// [`Error::Overflow`] si une borne, sur la piste ou dans la source,
    /// sort de l'étendue de [`Timecode`] ; sans ripple,
    /// [`Error::Collision`] si la borne étendue rencontre un voisin ;
    /// [`Error::TransitionTooLong`] si une transition gardée ne tient plus
    /// dans le clip rogné ; avec ripple, [`Error::Overflow`] si un clip ou
    /// un calque décalé sort de l'étendue de [`Timecode`] et, si le clip
    /// raccourcit, [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap)
    /// si un calque avancé rattrape un calque qui reste. Rien n'est écrit
    /// sur refus, sur aucun membre.
    pub fn trim(
        &mut self,
        clip: ClipId,
        trim: Trim,
        media: &impl MediaLookup,
    ) -> Result<(), Error> {
        self.on_grid(trim.delta)?;
        if trim.delta.num() == 0 {
            // Rien à écrire ; le clip et le verrou de sa piste se jugent
            // quand même.
            return self.located(clip).map(drop);
        }
        let members = self.members_of(clip);
        let mut plans = Vec::with_capacity(members.len());
        for member in members {
            plans.push(propagated(
                clip,
                member,
                self.plan_trim(member, trim, media),
            )?);
        }
        for (rank, plan) in plans {
            self.apply_trim(rank, plan)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Juge le rognage de `member` sur sa piste, par son rang, sans rien
    /// écrire.
    ///
    /// # Errors
    ///
    /// Ceux de [`Timeline::trim`] pour le clip nommé.
    fn plan_trim(
        &self,
        member: ClipId,
        trim: Trim,
        media: &impl MediaLookup,
    ) -> Result<(usize, Plan), Error> {
        let Located { rank, whole } = self.located(member)?;
        let media = media.media_of(&whole)?;
        Ok((rank, plan(&self.tracks[rank], &whole, trim, media)?))
    }

    /// Écrit sur la piste de rang `rank` ce que `plan` a jugé : le clip
    /// ôté, ce qui suit reculé ou avancé, le clip rogné posé, les
    /// transitions reposées.
    ///
    /// # Errors
    ///
    /// Ce qui a été jugé avant, et qui ne se produit donc plus.
    fn apply_trim(&mut self, rank: usize, plan: Plan) -> Result<(), Error> {
        let Plan {
            trimmed,
            kept,
            follow,
        } = plan;
        let track = self.tracks[rank].id();
        // Le clip est sur la piste : l'index le connaît, sauf s'il a été
        // écrit hors des opérations.
        self.take_clip(trimmed.id)
            .ok_or(Error::ClipIndexMismatch { clip: trimmed.id })?;
        if let Some(follow) = follow {
            self.follow(rank, follow)?;
        }
        self.place(track, trimmed)?;
        for (cut, transition) in kept {
            self.tracks[rank].set_transition(cut, transition)?;
        }
        Ok(())
    }
}
