//! Les calques de la timeline : les seules écritures publiques d'un calque
//! qui portent une plage, poser sur une piste texte et remplacer, et un
//! calque retrouvé par son identifiant, sur toute la pile.
//!
//! Pourquoi les écritures sont ici et non sur la piste : la règle de la trame
//! (`frames.rs`) a besoin de la cadence, qui est aux réglages de la
//! **timeline**. Une [`Track`](crate::Track) ne la porte pas, et lui en
//! passer une dupliquerait `TimelineSettings` par piste — deux valeurs qui
//! disent la même chose finiraient par se contredire. C'est la précédence
//! déjà écrite pour les clips, dont `Track::add_clip` est `pub(crate)`
//! depuis toujours et dont [`Timeline::add_clip`] est la porte.
//!
//! L'index par identifiant de la timeline ne suit que les clips : un calque
//! se cherche piste par piste, O(p + k) pour p pistes et k calques — des
//! titres, quelques dizaines par vidéo. Un second index serait un écrivain
//! de plus à tenir à jour à chaque ripple qui déplace un calque, pour une
//! recherche que ce parcours rend déjà sans délai sensible.

use crate::error::{Error, LayerError};
use crate::ids::{LayerId, TrackId};
use crate::text_layer::TextLayer;
use crate::timeline::Timeline;
use crate::track::Track;

impl Timeline {
    /// Pose `layer` sur sa `range` sur la piste `track`.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownTrack`] si aucune piste ne porte cet identifiant ;
    /// [`GridError::OffFrame`](crate::GridError::OffFrame) si une borne de
    /// `layer` tombe entre deux trames ; puis ce que la piste refuse :
    /// [`Error::WrongTrackKind`],
    /// [`LayerError::LayerOverlap`](crate::LayerError::LayerOverlap).
    pub fn add_layer(&mut self, track: TrackId, layer: TextLayer) -> Result<(), Error> {
        let at = self
            .position_of(track)
            .ok_or(Error::UnknownTrack { track })?;
        self.on_grid(layer.range.start())?;
        self.on_grid(layer.range.end())?;
        self.tracks[at].add_layer(layer)
    }

    /// Le calque `id` et la piste qui le porte ; `None` si aucun ne le
    /// porte.
    ///
    /// Rien n'empêche de poser deux calques sous un même identifiant, et
    /// [`Timeline::validate`] le rapporte
    /// ([`ViolationKind::DuplicateLayerId`](crate::ViolationKind::DuplicateLayerId)) :
    /// c'est alors le premier, dans l'ordre d'empilement puis par instant
    /// de début — celui que le rapport ne nomme pas.
    #[must_use]
    pub fn layer(&self, id: LayerId) -> Option<(&Track, &TextLayer)> {
        self.find_layer(id)
            .map(|(at, layer)| (&self.tracks[at], layer))
    }

    /// Remplace le calque de même identifiant que `layer` par `layer`, sur
    /// la piste qui le porte : plage, texte, style, ancre et position
    /// peuvent changer, ni l'identifiant ni la piste. Le calque désigné est
    /// celui que rend [`Timeline::layer`].
    ///
    /// La grille ne juge qu'une plage qui bouge : un calque relu hors trame
    /// d'un projet écrit avant SV-266 garde sa plage quand on n'en change
    /// que le texte ou le style, comme glisser la source d'un clip ne
    /// contrôle rien (`frames.rs`). Le déplacer, c'est le poser juste.
    ///
    /// # Errors
    ///
    /// [`LayerError::UnknownLayer`] si aucun calque ne porte l'identifiant
    /// de `layer` ; [`GridError::OffFrame`](crate::GridError::OffFrame) si
    /// sa plage change et qu'une de ses bornes tombe entre deux trames ;
    /// puis ce que la piste refuse :
    /// [`LayerError::LayerOverlap`]. Rien n'est écrit sur refus.
    pub fn replace_layer(&mut self, layer: TextLayer) -> Result<(), Error> {
        let (at, placed) = self
            .find_layer(layer.id)
            .ok_or(LayerError::UnknownLayer { layer: layer.id })?;
        if placed.range != layer.range {
            self.range_on_grid(layer.range)?;
        }
        self.tracks[at].replace_layer(layer)
    }

    /// Le rang de la piste qui porte le calque `id`, et ce calque : le
    /// premier dans l'ordre d'empilement, puis par instant de début.
    fn find_layer(&self, id: LayerId) -> Option<(usize, &TextLayer)> {
        self.tracks.iter().enumerate().find_map(|(at, track)| {
            track
                .layers()
                .find(|layer| layer.id == id)
                .map(|layer| (at, layer))
        })
    }
}

#[cfg(test)]
mod tests;
