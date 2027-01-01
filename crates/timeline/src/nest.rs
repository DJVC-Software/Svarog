//! Le contenu d'un bloc imbriqué (SV-525, ADR 0023) : des clips sur des
//! pistes, posés depuis zéro, que le projet garde une seule fois.
//!
//! **Le bloc est un clip comme un autre.** Il cite un [`MediaId`], et la
//! médiathèque du projet garde sous cet identifiant le contenu que voici,
//! au régime des médias générés (ADR 0021) : le bloc se déplace, se coupe,
//! se rogne et se règle par les opérations des clips, sans qu'une ligne
//! du domaine le distingue. Deux blocs qui citent le même média montrent
//! le même contenu : rien n'est copié qui pourrait diverger.
//!
//! **Chaque piste du contenu porte l'identifiant de la piste d'où ses
//! clips viennent** : c'est là que le désimbriquement les rend
//! (`timeline/nest/unnest.rs`). Ses réglages sont neutres — volume, muet,
//! solo — : ceux de la piste d'origine s'appliquent au bloc, s'il s'y pose,
//! et ne doivent pas s'appliquer deux fois.
//!
//! La relecture juge ce qu'une pose aurait jugé : au moins un clip, des
//! pistes vidéo ou son sans transition ni calque, aucun identifiant de clip
//! porté deux fois.

use std::collections::BTreeSet;

use serde::{Deserialize, Serialize};

use crate::error::{Error, NestError};
use crate::frame_rate::FrameRate;
use crate::ids::{AnyId, IdGen, MediaId};
use crate::media_ref::MediaRef;
use crate::timecode::Timecode;
use crate::timeline::{Timeline, TimelineSettings};
use crate::track::{Track, TrackKind};

/// Le contenu d'un bloc : ses pistes, du fond vers le haut.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Stored", into = "Stored")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    schemars(with = "Stored")
)]
pub struct Nest {
    tracks: Vec<Track>,
}

/// Ce qui s'écrit d'un [`Nest`], sous le nom du type.
#[derive(Serialize, Deserialize)]
#[serde(rename = "Nest", deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
struct Stored {
    /// Les pistes du contenu, du fond vers le haut, chacune sous
    /// l'identifiant de la piste d'où ses clips viennent.
    tracks: Vec<Track>,
}

impl Nest {
    /// Le contenu de `tracks`, jugé comme une relecture le juge.
    ///
    /// # Errors
    ///
    /// [`NestError::Empty`] sans clip ; [`NestError::WrongKind`] pour une
    /// piste ni vidéo ni son, ou qui porte des calques ;
    /// [`NestError::Transition`] pour une transition ;
    /// [`Error::DuplicateClip`] pour un identifiant porté deux fois.
    pub(crate) fn new(tracks: Vec<Track>) -> Result<Self, Error> {
        let mut seen = BTreeSet::new();
        for track in &tracks {
            let kind = matches!(track.kind(), TrackKind::Video | TrackKind::Audio);
            if !kind || track.layers().next().is_some() {
                return Err(NestError::WrongKind { track: track.id() }.into());
            }
            // Une transition est sur une coupe, où un clip commence.
            if let Some(clip) = track
                .transitions()
                .keys()
                .find_map(|at| track.clips().get(at))
            {
                return Err(NestError::Transition { clip: clip.id }.into());
            }
            for clip in track.clips().values() {
                if !seen.insert(clip.id) {
                    return Err(Error::DuplicateClip { id: clip.id });
                }
            }
        }
        if seen.is_empty() {
            return Err(NestError::Empty.into());
        }
        Ok(Self { tracks })
    }

    /// Les pistes du contenu, du fond vers le haut.
    #[must_use]
    pub fn tracks(&self) -> &[Track] {
        &self.tracks
    }

    /// La fin du dernier clip : ce que le bloc dure tout entier.
    #[must_use]
    pub fn duration(&self) -> Timecode {
        let end = self.tracks.iter().filter_map(Track::end).max();
        end.unwrap_or(Timecode::ZERO)
    }

    /// Le bloc tel que la timeline le lit sous `id`, à la cadence `rate` :
    /// une image s'il a une piste vidéo qui porte un clip, et toujours un
    /// son stéréo, celui que son rendu mélange.
    #[must_use]
    pub fn media_ref(&self, id: MediaId, rate: FrameRate) -> MediaRef {
        let video = self
            .tracks
            .iter()
            .any(|track| track.kind() == TrackKind::Video && !track.clips().is_empty());
        MediaRef {
            id,
            duration: self.duration(),
            has_video: video,
            audio_channels: 2,
            frame_rate: video.then_some(rate),
        }
    }

    /// Les médias que le contenu cite, une fois chacun : ce que la clé de
    /// son rendu hache, et ce qu'un retrait de média doit savoir cité.
    #[must_use]
    pub fn cited(&self) -> BTreeSet<MediaId> {
        self.tracks
            .iter()
            .flat_map(|track| track.clips().values())
            .map(|clip| clip.media)
            .collect()
    }

    /// Le contenu monté seul, aux réglages `settings` : la timeline que
    /// son rendu compile. Chaque clip garde son identifiant, chaque piste
    /// le sien.
    ///
    /// # Errors
    ///
    /// Ce que la pose des clips refuse, ce qu'un contenu jugé ne fait pas
    /// sur la grille de la timeline d'où il vient.
    pub fn timeline(&self, settings: TimelineSettings) -> Result<Timeline, Error> {
        let taken = self.tracks.iter().flat_map(|track| {
            let clips = track.clips().values().map(|clip| AnyId::from(clip.id));
            clips.chain([AnyId::from(track.id())])
        });
        let ids = IdGen::beyond(taken)?;
        Timeline::mounted(settings, ids, &self.tracks)
    }
}

impl Nest {
    /// Le contenu que porte `timeline`, la timeline de travail d'un bloc
    /// ouvert (SV-526) après qu'un geste l'a changée : ses pistes telles
    /// quelles, jugées comme une pose les juge.
    ///
    /// # Errors
    ///
    /// Celles de la relecture : aucun clip, une transition, un calque.
    pub fn of(timeline: &Timeline) -> Result<Self, Error> {
        Self::new(timeline.tracks().to_vec())
    }

    /// Le contenu monté pour s'éditer (SV-526), aux réglages `settings` :
    /// la timeline de [`Nest::timeline`], qui tire ses identifiants neufs
    /// de `ids`, le générateur du projet. Il y est déplacé, et `ids` reste
    /// vide jusqu'à ce que l'appelant le reprenne de la timeline
    /// ([`Timeline::ids_mut`]) : un clip posé dans un bloc ne prend ainsi
    /// jamais l'identifiant d'un clip du montage.
    ///
    /// # Errors
    ///
    /// Celles de [`Nest::timeline`] ; `ids` est alors intact.
    pub fn opened(&self, settings: TimelineSettings, ids: &mut IdGen) -> Result<Timeline, Error> {
        let mut timeline = Timeline::mounted(settings, IdGen::new(), &self.tracks)?;
        std::mem::swap(timeline.ids_mut(), ids);
        Ok(timeline)
    }
}

impl TryFrom<Stored> for Nest {
    type Error = Error;

    fn try_from(stored: Stored) -> Result<Self, Error> {
        Self::new(stored.tracks)
    }
}

impl From<Nest> for Stored {
    fn from(nest: Nest) -> Self {
        Self {
            tracks: nest.tracks,
        }
    }
}

#[cfg(test)]
mod tests;
