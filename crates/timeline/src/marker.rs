//! Marqueurs : des instants nommés de la timeline, tenus triés par position.
//!
//! Un marqueur appartient à la timeline, pas à une piste : un point de
//! contrôle ou une note de l'agent désigne un moment du montage, toutes
//! pistes confondues. [`Markers`] garde l'ordre par position quel que soit
//! l'ordre d'insertion, et deux marqueurs au même instant y tiennent tous les
//! deux.

use std::collections::{BTreeMap, BTreeSet, btree_map::Values};
use std::iter::Flatten;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::ids::MarkerId;
use crate::timecode::Timecode;

/// Instant nommé de la timeline.
///
/// Se pose dans les [`Markers`] de la timeline
/// ([`Timeline::markers_mut`](crate::Timeline::markers_mut)), qui les
/// tiennent triés par position.
///
/// ```
/// use svarog_timeline::{Error, IdGen, Marker, MarkerColor, MarkerId, Markers, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// let mut markers = Markers::new();
/// let checkpoint: MarkerId = ids.fresh()?;
/// markers.insert(Marker {
///     id: checkpoint,
///     at: Timecode::new(12, 1)?,
///     label: "Point de contrôle".to_owned(),
///     color: MarkerColor::Green,
///     note: Some("Voix validée jusqu'ici".to_owned()),
/// })?;
/// markers.insert(Marker {
///     id: ids.fresh()?,
///     at: Timecode::new(0, 1)?,
///     label: "Début".to_owned(),
///     color: MarkerColor::White,
///     note: None,
/// })?;
/// // Par position croissante, quel que soit l'ordre d'insertion.
/// let labels: Vec<&str> = markers.iter().map(|marker| marker.label.as_str()).collect();
/// assert_eq!(labels, ["Début", "Point de contrôle"]);
/// // Retiré sous son identifiant, et rendu.
/// assert_eq!(markers.remove(checkpoint).map(|marker| marker.at), Some(Timecode::new(12, 1)?));
/// assert_eq!(markers.iter().count(), 1);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Marker {
    /// Identifiant sous lequel le marqueur est retiré ou modifié.
    pub id: MarkerId,
    /// Instant marqué.
    pub at: Timecode,
    /// Titre court, montré sur la règle de temps.
    pub label: String,
    /// Catégorie visuelle.
    pub color: MarkerColor,
    /// Texte libre : la note de l'agent ou du relecteur.
    pub note: Option<String>,
}

/// Couleur d'un marqueur : une catégorie, pas une valeur RVB.
///
/// Les huit teintes des éditeurs de montage courants. Ce qu'elles signifient
/// appartient à qui pose le marqueur ; leur rendu, à l'interface de revue.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum MarkerColor {
    /// Rouge.
    Red,
    /// Orange.
    Orange,
    /// Jaune.
    Yellow,
    /// Vert.
    Green,
    /// Cyan.
    Cyan,
    /// Bleu.
    Blue,
    /// Violet.
    Purple,
    /// Blanc.
    White,
}

/// Marqueurs de la timeline, toujours triés par position.
///
/// Indexés par instant : la carte tient l'ordre, et les marqueurs d'un même
/// instant se suivent dans l'ordre d'insertion. Un marqueur ne se lit qu'en
/// lecture seule, par [`Markers::iter`] : déplacer un marqueur, c'est le
/// retirer puis le réinsérer, pour que l'index ne mente jamais sur `at`.
/// Sérialisés comme la liste que [`Markers::iter`] donne, et relus par
/// [`Markers::insert`] (`serialize/lists.rs`) : l'index ne s'écrit pas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Marker>", into = "Vec<Marker>")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Markers {
    by_position: BTreeMap<Timecode, Vec<Marker>>,
}

impl Markers {
    /// Collection vide.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            by_position: BTreeMap::new(),
        }
    }

    /// Ajoute un marqueur à sa position ; au même instant qu'un autre, il
    /// vient après lui.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateMarker`] si un marqueur porte déjà cet identifiant.
    pub fn insert(&mut self, marker: Marker) -> Result<(), Error> {
        // Un rang qui dépasse le groupe pose après le dernier (`rank.rs`).
        self.insert_at(marker, usize::MAX)
    }

    /// Retire le marqueur `id` et le rend ; `None` s'il n'y est pas.
    pub fn remove(&mut self, id: MarkerId) -> Option<Marker> {
        self.remove_ranked(id).map(|(marker, _)| marker)
    }

    /// Les marqueurs par position croissante ; au même instant, dans l'ordre
    /// d'insertion.
    pub fn iter(&self) -> Flatten<Values<'_, Timecode, Vec<Marker>>> {
        self.by_position.values().flatten()
    }

    /// Le même ordre que [`Markers::iter`], la collection consommée.
    pub(crate) fn into_sorted(self) -> impl Iterator<Item = Marker> {
        self.by_position.into_values().flatten()
    }

    /// Chaque identifiant ne désigne qu'un marqueur : ce que [`Markers::insert`]
    /// garde pas à pas, prouvé sur l'état entier.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateMarker`] nommant le premier identifiant porté deux fois.
    pub fn check_invariants(&self) -> Result<(), Error> {
        let mut seen = BTreeSet::new();
        self.iter()
            .find(|marker| !seen.insert(marker.id))
            .map_or(Ok(()), |twin| Err(Error::DuplicateMarker { id: twin.id }))
    }
}

impl<'a> IntoIterator for &'a Markers {
    type Item = &'a Marker;
    type IntoIter = Flatten<Values<'a, Timecode, Vec<Marker>>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

mod rank;
#[cfg(test)]
mod tests;
