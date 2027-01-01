//! Désimbriquer un bloc (SV-525) : rendre à leurs pistes les clips qu'il
//! montre.
//!
//! **Ce que le bloc montre, pas tout son contenu** : un bloc rogné ou
//! coupé ne joue qu'une part, `source`, du contenu. Le contenu se monte
//! seul (`Nest::timeline`), s'y coupe aux deux bornes par la scission du
//! domaine — qui sait la vitesse, l'envers et l'image figée de chaque
//! clip —, et seuls les morceaux d'entre les bornes reviennent, décalés
//! de la place du bloc, sous des identifiants neufs : deux blocs du même
//! contenu se désimbriquent tous deux sans qu'un clip porte deux fois le
//! même.
//!
//! **Chaque clip revient sur la piste d'où il venait**, qui porte
//! l'identifiant de sa piste du contenu. Les réglages du bloc lui-même —
//! transformation, opacité, fondus, fusion — s'en vont avec lui : ils
//! étaient ceux du bloc, pas de ses clips. Son temps, lui, ne se perd pas
//! en silence : un bloc accéléré, ralenti, inversé ou figé est refusé.

use crate::clip::Clip;
use crate::error::{Error, NestError};
use crate::ids::{ClipId, TrackId};
use crate::nest::Nest;
use crate::range::TimeRange;
use crate::ratio::Ratio;
use crate::timeline::Timeline;

impl Timeline {
    /// Remplace le bloc `block`, dont `nest` est le contenu, par les clips
    /// qu'il montre, chacun sur sa piste d'origine ; rend leurs
    /// identifiants, piste par piste et dans l'ordre du temps.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`], [`Error::TrackLocked`] pour le bloc ;
    /// [`NestError::Retimed`] pour un bloc dont le temps n'est pas celui
    /// de son contenu ; [`Error::UnknownTrack`] si une piste d'origine a
    /// été retirée, [`Error::TrackLocked`] si elle est verrouillée ;
    /// [`Error::Overlap`] si un clip posé depuis occupe la place d'un
    /// clip rendu. Rien n'est écrit sur refus.
    pub fn unnest(&mut self, block: ClipId, nest: &Nest) -> Result<Vec<ClipId>, Error> {
        let whole = self.located(block)?.whole;
        if whole.speed != Ratio::default() || whole.reverse || whole.freeze {
            return Err(NestError::Retimed { clip: block }.into());
        }
        let shown = shown(nest, self.settings(), whole.source)?;
        let shift = whole.position.checked_sub(whole.source.start())?;
        let mut placed = Vec::with_capacity(shown.len());
        for (track, clip) in &shown {
            self.check_open(*track)?;
            let mut back = clip.clone();
            back.id = self.fresh()?;
            back.position = clip.position.checked_add(shift)?;
            placed.push((*track, back));
        }
        let before = self.snapshot_all();
        self.remove_clip(block);
        let ids: Vec<ClipId> = placed.iter().map(|(_, clip)| clip.id).collect();
        for (track, clip) in placed {
            if let Err(refused) = self.add_clip(track, clip) {
                self.restore(&before)?;
                return Err(refused);
            }
        }
        Ok(ids)
    }

    /// Rien, ou le refus d'une piste d'origine absente ou verrouillée.
    fn check_open(&self, track: TrackId) -> Result<(), Error> {
        match self.track(track) {
            None => Err(Error::UnknownTrack { track }),
            Some(found) if found.locked => Err(Error::TrackLocked { track }),
            Some(_) => Ok(()),
        }
    }
}

/// Les clips de `nest` entre les bornes de `window`, coupés à elles, avec
/// la piste de chacun.
fn shown(
    nest: &Nest,
    settings: crate::timeline::TimelineSettings,
    window: TimeRange,
) -> Result<Vec<(TrackId, Clip)>, Error> {
    let mut mounted = nest.timeline(settings)?;
    let tracks: Vec<TrackId> = mounted.tracks().iter().map(crate::Track::id).collect();
    for track in &tracks {
        for at in [window.start(), window.end()] {
            if mounted.to_cut(*track, at)? {
                mounted.split(*track, at)?;
            }
        }
    }
    let mut shown = Vec::new();
    for track in mounted.tracks() {
        for clip in track.clips_in(window) {
            shown.push((track.id(), clip.clone()));
        }
    }
    Ok(shown)
}
