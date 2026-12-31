//! Les calques texte d'une piste `Text` : poser, remplacer, retirer, lire.
//!
//! Sur le modèle des clips, jusqu'à la visibilité : indexés par instant de
//! début, jamais deux sur un même instant, une piste d'une autre nature les
//! refuse, et la pose et le remplacement sont `pub(crate)` — les portes
//! publiques sont [`Timeline::add_layer`](crate::Timeline::add_layer) et
//! [`Timeline::replace_layer`](crate::Timeline::replace_layer), qui seules
//! connaissent la cadence. Un calque se désigne par son identifiant, que l'index ne
//! connaît pas : remplacer ou retirer parcourt les calques de la piste,
//! O(k) — des titres, pas dix mille clips.

use crate::error::{Error, LayerError};
use crate::ids::LayerId;
use crate::range::TimeRange;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::track::{Track, TrackKind};

impl Track {
    /// Pose `layer` sur sa `range`.
    ///
    /// `pub(crate)` : la règle de la trame (SV-266) a besoin de la cadence,
    /// qui est aux réglages de la timeline et non de la piste. La porte
    /// publique est [`Timeline::add_layer`](crate::Timeline::add_layer),
    /// comme [`Timeline::add_clip`](crate::Timeline::add_clip) l'est pour
    /// `add_clip`.
    ///
    /// # Errors
    ///
    /// [`Error::WrongTrackKind`] si la piste n'est pas de nature
    /// [`TrackKind::Text`] ; [`LayerError::LayerOverlap`] si `layer`
    /// partage un instant avec un calque déjà posé.
    pub(crate) fn add_layer(&mut self, layer: TextLayer) -> Result<(), Error> {
        self.expect_text()?;
        if let Some(placed) = self.layer_over(layer.range, None) {
            return Err(self.overlap(placed, &layer));
        }
        self.layers.insert(layer.range.start(), layer);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Remplace le calque qui porte l'identifiant de `layer` par `layer`,
    /// réindexé sous son nouveau début : plage, texte, style, ancre et
    /// position peuvent changer, pas l'identifiant qui le désigne.
    ///
    /// Le chevauchement se juge contre les autres calques seulement : un
    /// calque ne se chevauche pas lui-même, et se déplacer sur une plage qui
    /// recouvre l'ancienne est permis. Un identifiant porté deux fois sur
    /// la piste — ce que [`Track::add_layer`] ne refuse pas — désigne le
    /// premier par instant de début.
    ///
    /// `pub(crate)` pour la même raison que [`Track::add_layer`] : une plage
    /// neuve se juge sur la trame, que la piste ne connaît pas. La porte
    /// publique est [`Timeline::replace_layer`](crate::Timeline::replace_layer).
    ///
    /// # Errors
    ///
    /// [`Error::WrongTrackKind`] si la piste n'est pas de nature
    /// [`TrackKind::Text`] ; [`LayerError::UnknownLayer`] si aucun calque
    /// de la piste ne porte cet identifiant ; [`LayerError::LayerOverlap`]
    /// si `layer` partage un instant avec un autre calque. Rien n'est écrit
    /// sur refus.
    pub(crate) fn replace_layer(&mut self, layer: TextLayer) -> Result<(), Error> {
        self.expect_text()?;
        let key = self
            .key_of(layer.id)
            .ok_or(LayerError::UnknownLayer { layer: layer.id })?;
        if let Some(placed) = self.layer_over(layer.range, Some(key)) {
            return Err(self.overlap(placed, &layer));
        }
        // Retirer avant de poser : si le début ne change pas, poser d'abord
        // écraserait l'ancien sous la même clé, et le retrait emporterait
        // le neuf.
        self.layers.remove(&key);
        self.layers.insert(layer.range.start(), layer);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        Ok(())
    }

    /// Retire le calque `id` et le rend ; `None` si aucun calque de la
    /// piste ne le porte. Un identifiant porté deux fois désigne le premier
    /// par instant de début, comme pour le remplacement.
    pub fn remove_layer(&mut self, id: LayerId) -> Option<TextLayer> {
        let key = self.key_of(id)?;
        let removed = self.layers.remove(&key);
        debug_assert_eq!(self.check_invariants(), Ok(()));
        removed
    }

    /// Calques par instant de début croissant.
    pub fn layers(&self) -> impl Iterator<Item = &TextLayer> {
        self.layers.values()
    }

    /// La règle des calques : une piste `Text` seulement, et deux calques
    /// consécutifs ne partagent aucun instant. [`Track::add_layer`] et
    /// [`Track::replace_layer`] l'appliquent avant d'écrire,
    /// `check_invariants` la rejoue sur l'état.
    pub(super) fn check_layers(&self) -> Result<(), Error> {
        if self.kind != TrackKind::Text && !self.layers.is_empty() {
            return Err(self.wrong_kind());
        }
        let mut previous: Option<&TextLayer> = None;
        for layer in self.layers.values() {
            if let Some(placed) = previous
                && placed.range.overlaps(&layer.range)
            {
                return Err(self.overlap(placed, layer));
            }
            previous = Some(layer);
        }
        Ok(())
    }

    fn expect_text(&self) -> Result<(), Error> {
        if self.kind == TrackKind::Text {
            return Ok(());
        }
        Err(self.wrong_kind())
    }

    fn wrong_kind(&self) -> Error {
        Error::WrongTrackKind {
            track: self.id,
            kind: self.kind,
            expected: TrackKind::Text,
        }
    }

    /// `placed`, déjà sur la piste, et `layer`, qui empiète sur lui.
    fn overlap(&self, placed: &TextLayer, layer: &TextLayer) -> Error {
        LayerError::LayerOverlap {
            track: self.id,
            a: placed.id,
            b: layer.id,
        }
        .into()
    }

    /// La clé du premier calque, par instant de début, qui porte `id`.
    fn key_of(&self, id: LayerId) -> Option<Timecode> {
        self.layers
            .iter()
            .find(|(_, layer)| layer.id == id)
            .map(|(&key, _)| key)
    }

    /// Un calque posé qui partage un instant avec `range`, hors celui de la
    /// clé `skip`.
    fn layer_over(&self, range: TimeRange, skip: Option<Timecode>) -> Option<&TextLayer> {
        // Les calques posés sont disjoints et triés : seuls le dernier qui
        // commence au plus tard à `range.start` et le premier qui commence
        // après peuvent toucher `range`. Celui de `skip` est sauté, non
        // compté : c'est le voisin d'au-delà qui peut alors toucher `range`.
        let other = |(key, _): &(&Timecode, &TextLayer)| Some(**key) != skip;
        let before = self.layers.range(..=range.start()).rev().find(other);
        let after = self.layers.range(range.start()..).find(other);
        before
            .into_iter()
            .chain(after)
            .map(|(_, placed)| placed)
            .find(|placed| placed.range.overlaps(&range))
    }
}

#[cfg(test)]
mod tests;
