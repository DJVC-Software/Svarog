//! Ce qu'un clip joue sans quitter sa place : s'il sort au rendu, à
//! quelle vitesse (SV-270), à quel volume et avec quels fondus (SV-391),
//! et ce qu'on fait de son image (SV-396, SV-397).
//!
//! Activer ou désactiver n'écrit que le drapeau : la place, la durée et
//! les deux coupes restent, leurs transitions avec. Changer la vitesse
//! garde la position et la source ; la fin suit, à `position + durée de
//! la source ÷ vitesse` (`clip.rs`). C'est le rognage de la sortie sans
//! ripple (`trim`), la source en moins : la fin déplacée rencontre un
//! voisin ([`Error::Collision`]), la coupe qu'elle quitte emporte sa
//! transition, comme au rognage, et la coupe du début garde la sienne si
//! elle tient encore dans le clip ([`Error::TransitionTooLong`]). Une
//! vitesse nulle est refusée ici, à l'écriture ([`Error::ZeroSpeed`]),
//! et non au rendu.
//!
//! La règle de la trame (SV-266) juge l'écart de la fin, comme le
//! rognage juge le sien, et non la fin : sur une timeline tenue à la
//! trame, c'est la même règle ; sur une timeline relue hors trame, la
//! vitesse d'avant remet la fin d'avant par l'écart opposé, qui tombe sur
//! la trame si l'aller y tombait. Jugée sur la fin, une vitesse qui la
//! ramène sur la trame passerait, et son retour, qui l'en ressort, serait
//! refusé : l'historique (`editor`) ne pourrait plus la défaire.
//!
//! Ni l'une ni l'autre ne se propage aux membres d'un groupe de liens : le
//! lien tient des places, non une façon de jouer — couper le son d'une
//! prise dont l'image reste est un geste de montage —, et un membre
//! ralenti garde son lien, sa fin désynchronisée, comme un membre glissé
//! (`links`). Le verrou de la piste les refuse ([`Error::TrackLocked`]).
//! Rien n'est écrit sur refus ; le clip est ôté puis reposé (`clips`),
//! jamais modifié en place, ce que `stored_range` suppose.

use crate::clip::{Clip, ClipSound, Look};
use crate::error::Error;
use crate::ids::ClipId;
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::timeline::Timeline;
use crate::timeline::index::Located;
use crate::track::stored_range;
use crate::transition::Transition;

#[cfg(test)]
mod tests;

/// Ce qu'un changement de vitesse a remplacé : de quoi le défaire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Retimed {
    /// La vitesse d'avant.
    pub(crate) speed: Ratio,
    /// La transition de la coupe que la fin a quittée, sur cette coupe :
    /// partie avec elle.
    pub(crate) dropped: Option<(Timecode, Transition)>,
}

impl Timeline {
    /// Active ou désactive le clip `clip` et rend son état d'avant ; rien
    /// n'est écrit s'il y était déjà.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée,
    /// même s'il n'y a rien à écrire.
    pub(crate) fn set_enabled(&mut self, clip: ClipId, enabled: bool) -> Result<bool, Error> {
        let Located { rank, whole } = self.located(clip)?;
        if whole.enabled != enabled {
            let kept = self.transitions_of(rank, &whole);
            self.repose(rank, Clip { enabled, ..whole }, kept)?;
        }
        Ok(whole.enabled)
    }

    /// Écrit `sound` sur le clip `clip` et rend le réglage d'avant, de
    /// même nature ; rien n'est écrit s'il y était déjà (SV-391). La place
    /// et la durée restent, les transitions des deux coupes avec.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée,
    /// même s'il n'y a rien à écrire ; [`Error::FadesTooLong`] si un fondu
    /// est négatif ou si les deux ne tiennent pas dans le clip.
    pub(crate) fn set_sound(&mut self, clip: ClipId, sound: ClipSound) -> Result<ClipSound, Error> {
        let Located { rank, whole } = self.located(clip)?;
        let before = sound.read(&whole);
        if before != sound {
            let changed = sound.applied(whole.clone());
            changed.check_fades()?;
            let kept = self.transitions_of(rank, &whole);
            self.repose(rank, changed, kept)?;
        }
        Ok(before)
    }

    /// Écrit `look` — la transformation (SV-396) ou la couleur (SV-397)
    /// de l'image — sur le clip `clip` et rend celle d'avant, de même
    /// nature ; rien n'est écrit si elle y était déjà. La place, la durée
    /// et les transitions des deux coupes restent.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée,
    /// même s'il n'y a rien à écrire.
    pub(crate) fn set_look(&mut self, clip: ClipId, look: Look) -> Result<Look, Error> {
        let Located { rank, whole } = self.located(clip)?;
        let before = look.read(&whole);
        if before != look {
            let kept = self.transitions_of(rank, &whole);
            self.repose(rank, look.applied(whole), kept)?;
        }
        Ok(before)
    }

    /// Les transitions posées sur les deux coupes de `whole`, sur la piste
    /// de rang `rank`.
    fn transitions_of(&self, rank: usize, whole: &Clip) -> Vec<(Timecode, Transition)> {
        let track = &self.tracks[rank];
        [whole.position, stored_range(whole).end()]
            .into_iter()
            .filter_map(|cut| track.transition_at(cut).map(|fade| (cut, fade.clone())))
            .collect()
    }

    /// Donne la vitesse `speed` au clip `clip`, sa position et sa source
    /// gardées, et rend la vitesse d'avant avec la transition que sa fin a
    /// emportée ; rien n'est écrit si elle y était déjà.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée,
    /// même s'il n'y a rien à écrire ; [`Error::ZeroSpeed`] si la vitesse
    /// est nulle ; [`Error::Overflow`] si la durée à cette vitesse ou la
    /// fin sort de l'étendue de [`Timecode`] ;
    /// [`GridError::OffFrame`](crate::GridError::OffFrame) si l'écart de la
    /// fin tombe entre deux trames ; [`Error::Collision`] si la fin
    /// allongée rencontre un voisin ; [`Error::TransitionTooLong`] si la
    /// transition du début ne tient plus dans le clip ;
    /// [`Error::FadesTooLong`] si ses fondus n'y tiennent plus.
    pub(crate) fn set_speed(&mut self, clip: ClipId, speed: Ratio) -> Result<Retimed, Error> {
        let Located { rank, whole } = self.located(clip)?;
        let mut retimed = Retimed {
            speed: whole.speed,
            dropped: None,
        };
        if speed == whole.speed {
            return Ok(retimed);
        }
        // Les images clés restent sur leurs trames de la source (SV-422).
        let old = whole.speed;
        let clock = |at: Timecode| at.checked_mul_ratio(old)?.checked_div(speed);
        let transform = whole.transform.retimed(&clock)?;
        let video_effects = whole.video_effects.retimed(&clock)?;
        let changed = Clip {
            speed,
            transform,
            video_effects,
            ..whole.clone()
        };
        let played = changed.timeline_range()?;
        changed.check_fades()?;
        let end = stored_range(&whole).end();
        self.on_grid(played.end().checked_sub(end)?)?;
        let track = &self.tracks[rank];
        if let Some(with) = track.blocking(played, clip) {
            return Err(Error::Collision { clip, with });
        }
        let kept = track.transition_kept(whole.position, played.duration())?;
        retimed.dropped = track.transition_at(end).map(|fade| (end, fade.clone()));
        self.repose(rank, changed, kept.into_iter().collect())?;
        Ok(retimed)
    }

    /// Ôte de la piste de rang `rank` le clip qui porte l'identifiant de
    /// `clip`, y pose `clip`, puis les transitions `kept` sur leur coupe.
    ///
    /// # Errors
    ///
    /// Ce qui a été jugé avant, et qui ne se produit donc plus.
    fn repose(
        &mut self,
        rank: usize,
        clip: Clip,
        kept: Vec<(Timecode, Transition)>,
    ) -> Result<(), Error> {
        let track = self.tracks[rank].id();
        // Le clip est sur la piste : l'index le connaît, sauf s'il a été
        // écrit hors des opérations.
        self.take_clip(clip.id)
            .ok_or(Error::ClipIndexMismatch { clip: clip.id })?;
        self.place(track, clip)?;
        for (cut, transition) in kept {
            self.tracks[rank].set_transition(cut, transition)?;
        }
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }
}
