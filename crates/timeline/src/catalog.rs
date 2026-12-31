//! Les médias que les clips désignent, par identifiant : une table que
//! l'appelant remplit et passe à une opération qui borne la source de
//! clips dont elle n'a que le [`MediaId`], et ce qu'une opération demande
//! à ce qu'on lui passe ([`MediaLookup`]).
//!
//! La timeline ne garde pas les médias : [`Clip::new`](crate::Clip::new)
//! reçoit le [`MediaRef`] du clip qu'il borne.
//! [`Timeline::slide`](crate::Timeline::slide) borne la source de deux
//! voisins que l'appelant ne nomme pas ; il passe cette table plutôt qu'une
//! fonction de recherche, pour que le domaine reste une donnée et que la
//! timeline puisse un jour la porter elle-même — le jour où le projet
//! (SV-040, SV-042) la relit avec ses pistes.
//! [`Timeline::trim`](crate::Timeline::trim) et
//! [`Timeline::slip`](crate::Timeline::slip) bornent le clip nommé et,
//! s'il est lié, ses membres, que l'appelant ne nomme pas non plus ;
//! [`Timeline::move_clip`](crate::Timeline::move_clip) lit le média du
//! clip nommé pour juger la piste d'arrivée. Les trois acceptent l'un ou
//! l'autre : le seul média quand tous le jouent, la table sinon.

use std::collections::BTreeMap;

use crate::clip::Clip;
use crate::error::Error;
use crate::ids::MediaId;
use crate::media_ref::MediaRef;

/// Médias par identifiant.
///
/// Se construit vide ou depuis un itérateur de [`MediaRef`] ; deux
/// références au même identifiant, la dernière gagne.
///
/// ```
/// use svarog_timeline::{
///     Clip, Error, FrameRate, IdGen, MediaCatalog, MediaLookup, MediaRef, TimeRange, Timecode,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// let interview = MediaRef {
///     id: ids.fresh()?,
///     duration: Timecode::new(90, 1)?,
///     has_video: true,
///     audio_channels: 2,
///     frame_rate: Some(FrameRate::FPS_25),
/// };
/// let music = MediaRef {
///     id: ids.fresh()?,
///     duration: Timecode::new(180, 1)?,
///     has_video: false,
///     audio_channels: 2,
///     frame_rate: None,
/// };
/// let catalog: MediaCatalog = [interview, music].into_iter().collect();
/// assert_eq!(catalog.get(music.id), Some(&music));
/// // Ce qu'une opération en lit : le média d'un clip, ou le refus qui le nomme.
/// let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(5, 1)?)?;
/// let clip = Clip::new(ids.fresh()?, &interview, source, Timecode::new(0, 1)?)?;
/// assert_eq!(catalog.media_of(&clip)?, &interview);
/// assert!(matches!(music.media_of(&clip), Err(Error::WrongMedia { .. })));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct MediaCatalog {
    by_id: BTreeMap<MediaId, MediaRef>,
}

impl MediaCatalog {
    /// Catalogue vide.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            by_id: BTreeMap::new(),
        }
    }

    /// Note `media` sous son identifiant et rend la référence qu'elle
    /// remplace, s'il y en avait une.
    pub fn insert(&mut self, media: MediaRef) -> Option<MediaRef> {
        self.by_id.insert(media.id, media)
    }

    /// Le média `id`, s'il est au catalogue.
    #[must_use]
    pub fn get(&self, id: MediaId) -> Option<&MediaRef> {
        self.by_id.get(&id)
    }
}

/// Ce qu'une opération qui borne la source de clips reçoit pour trouver
/// le média de chacun : un [`MediaRef`], quand tous les clips touchés le
/// jouent, ou un [`MediaCatalog`], quand ils jouent des médias différents.
///
/// Le refus dit lequel manque : un média seul refuse un clip d'un autre
/// média ([`Error::WrongMedia`]), un catalogue un clip dont le média n'y
/// figure pas ([`Error::UnknownMedia`]).
pub trait MediaLookup {
    /// Le média de `clip`, dont la durée borne sa source.
    ///
    /// # Errors
    ///
    /// [`Error::WrongMedia`] ou [`Error::UnknownMedia`] si `clip` joue un
    /// média que la source ne donne pas.
    fn media_of(&self, clip: &Clip) -> Result<&MediaRef, Error>;
}

impl MediaLookup for MediaRef {
    fn media_of(&self, clip: &Clip) -> Result<&MediaRef, Error> {
        if self.id != clip.media {
            return Err(Error::WrongMedia {
                clip: clip.id,
                media: self.id,
                expected: clip.media,
            });
        }
        Ok(self)
    }
}

impl MediaLookup for MediaCatalog {
    fn media_of(&self, clip: &Clip) -> Result<&MediaRef, Error> {
        self.get(clip.media).ok_or(Error::UnknownMedia {
            clip: clip.id,
            media: clip.media,
        })
    }
}

impl FromIterator<MediaRef> for MediaCatalog {
    fn from_iter<I: IntoIterator<Item = MediaRef>>(iter: I) -> Self {
        Self {
            by_id: iter.into_iter().map(|media| (media.id, media)).collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::ids::IdGen;
    use crate::range::TimeRange;
    use crate::timecode::Timecode;

    use super::*;

    type TestResult = Result<(), Error>;

    /// Média muet de `seconds` secondes.
    fn media(ids: &mut IdGen, seconds: i64) -> Result<MediaRef, Error> {
        Ok(MediaRef {
            id: ids.fresh()?,
            duration: Timecode::new(seconds, 1)?,
            has_video: true,
            audio_channels: 0,
            frame_rate: None,
        })
    }

    #[test]
    fn a_catalog_finds_a_media_by_id_and_the_last_inserted_wins() -> TestResult {
        let mut ids = IdGen::new();
        let first = media(&mut ids, 6)?;
        let second = media(&mut ids, 9)?;
        let mut catalog: MediaCatalog = [first, second].into_iter().collect();
        assert_eq!(catalog.get(first.id), Some(&first));
        assert_eq!(catalog.get(second.id), Some(&second));
        let unknown: MediaId = ids.fresh()?;
        assert_eq!(catalog.get(unknown), None);
        let longer = MediaRef {
            duration: Timecode::new(12, 1)?,
            ..first
        };
        assert_eq!(catalog.insert(longer), Some(first));
        assert_eq!(catalog.get(first.id), Some(&longer));
        assert_eq!(MediaCatalog::new(), MediaCatalog::default());
        Ok(())
    }

    #[test]
    fn media_of_names_the_clip_whose_media_is_missing() -> TestResult {
        let mut ids = IdGen::new();
        let known = media(&mut ids, 6)?;
        let stranger = media(&mut ids, 6)?;
        let catalog: MediaCatalog = [known].into_iter().collect();
        let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
        let at = Timecode::new(0, 1)?;
        let placed = Clip::new(ids.fresh()?, &known, source, at)?;
        assert_eq!(catalog.media_of(&placed), Ok(&known));
        let orphan = Clip::new(ids.fresh()?, &stranger, source, at)?;
        let refused = catalog.media_of(&orphan);
        assert_eq!(
            refused,
            Err(Error::UnknownMedia {
                clip: orphan.id,
                media: stranger.id,
            })
        );
        assert_eq!(
            refused.map_err(|error| error.to_string()),
            Err("clip ClipId(3) : média MediaId(1) absent du catalogue".to_owned())
        );
        Ok(())
    }

    #[test]
    fn a_media_alone_gives_itself_to_its_clips_and_refuses_the_others() -> TestResult {
        let mut ids = IdGen::new();
        let known = media(&mut ids, 6)?;
        let stranger = media(&mut ids, 6)?;
        let source = TimeRange::new(Timecode::new(0, 1)?, Timecode::new(1, 1)?)?;
        let at = Timecode::new(0, 1)?;
        let placed = Clip::new(ids.fresh()?, &known, source, at)?;
        assert_eq!(known.media_of(&placed), Ok(&known));
        let orphan = Clip::new(ids.fresh()?, &stranger, source, at)?;
        assert_eq!(
            known.media_of(&orphan),
            Err(Error::WrongMedia {
                clip: orphan.id,
                media: known.id,
                expected: stranger.id,
            }),
            "le refus d'un média seul est celui de `trim` et `slip`"
        );
        Ok(())
    }
}
