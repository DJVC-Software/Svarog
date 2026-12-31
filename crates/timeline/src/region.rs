//! Région : un intervalle de la timeline qui porte un libellé et une raison.
//!
//! Une région appartient à la timeline, pas à une piste : « à revoir » ou
//! « à faire » désigne un moment du montage, toutes pistes confondues, et un
//! chapitre découpe le programme fini, pas une piste. [`Regions`] garde
//! l'ordre par instant de début quel que soit l'ordre d'insertion, sur le
//! modèle de [`Markers`](crate::Markers).

use std::collections::BTreeMap;
use std::collections::BTreeSet;
use std::collections::btree_map::Values;
use std::iter::Flatten;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::ids::RegionId;
use crate::range::TimeRange;
use crate::timecode::Timecode;

/// Intervalle nommé de la timeline.
///
/// L'intervalle est un [`TimeRange`] : jamais vide, semi-ouvert. Deux régions
/// peuvent se chevaucher, un chapitre et une zone à revoir par exemple. Se
/// pose dans les [`Regions`] de la timeline
/// ([`Timeline::regions_mut`](crate::Timeline::regions_mut)), qui les
/// tiennent triées par instant de début.
///
/// ```
/// use svarog_timeline::{Error, IdGen, Region, RegionId, RegionKind, Regions, TimeRange, Timecode};
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// let mut regions = Regions::new();
/// let chapter: RegionId = ids.fresh()?;
/// regions.insert(Region {
///     id: chapter,
///     range: TimeRange::new(Timecode::new(30, 1)?, Timecode::new(60, 1)?)?,
///     label: "Chapitre 2".to_owned(),
///     kind: RegionKind::Chapter,
/// })?;
/// regions.insert(Region {
///     id: ids.fresh()?,
///     range: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(45, 1)?)?,
///     label: "Voix à revoir".to_owned(),
///     kind: RegionKind::Review,
/// })?;
/// // Par instant de début croissant, même quand elles se chevauchent.
/// let labels: Vec<&str> = regions.iter().map(|region| region.label.as_str()).collect();
/// assert_eq!(labels, ["Voix à revoir", "Chapitre 2"]);
/// // Retirée sous son identifiant, et rendue.
/// assert_eq!(regions.remove(chapter).map(|region| region.kind), Some(RegionKind::Chapter));
/// assert_eq!(regions.iter().count(), 1);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Region {
    /// Identifiant sous lequel la région est retirée ou modifiée.
    pub id: RegionId,
    /// Intervalle couvert.
    pub range: TimeRange,
    /// Titre court, montré à la revue et repris comme nom de chapitre.
    pub label: String,
    /// Ce que la région signale.
    pub kind: RegionKind,
}

/// Raison d'être d'une [`Region`].
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum RegionKind {
    /// Passage qu'un humain doit revoir avant de valider.
    Review,
    /// Travail que l'agent doit encore faire sur ce passage.
    Todo,
    /// Chapitre du programme fini, repris dans les métadonnées du rendu.
    Chapter,
}

/// Régions de la timeline, toujours triées par instant de début.
///
/// Indexées par `range.start` : la carte tient l'ordre, et les régions d'un
/// même début se suivent dans l'ordre d'insertion. Une région ne se lit qu'en
/// lecture seule, par [`Regions::iter`] : déplacer une région, c'est la
/// retirer puis la réinsérer, pour que l'index ne mente jamais sur `range`.
/// Sérialisées comme la liste que [`Regions::iter`] donne, et relues par
/// [`Regions::insert`] (`serialize/lists.rs`) : l'index ne s'écrit pas.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(try_from = "Vec<Region>", into = "Vec<Region>")]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Regions {
    by_start: BTreeMap<Timecode, Vec<Region>>,
}

impl Regions {
    /// Collection vide.
    #[must_use]
    pub const fn new() -> Self {
        Self {
            by_start: BTreeMap::new(),
        }
    }

    /// Ajoute une région à son instant de début ; au même début qu'une
    /// autre, elle vient après elle.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateRegion`] si une région porte déjà cet identifiant.
    pub fn insert(&mut self, region: Region) -> Result<(), Error> {
        if self.iter().any(|existing| existing.id == region.id) {
            return Err(Error::DuplicateRegion { id: region.id });
        }
        self.by_start
            .entry(region.range.start())
            .or_default()
            .push(region);
        Ok(())
    }

    /// Retire la région `id` et la rend ; `None` si elle n'y est pas.
    pub fn remove(&mut self, id: RegionId) -> Option<Region> {
        let mut removed = None;
        // Recherche et retrait en une passe : un second accès par début aurait
        // un cas « instant absent » impossible, et pourtant à écrire.
        self.by_start.retain(|_, group| {
            if removed.is_none()
                && let Some(index) = group.iter().position(|region| region.id == id)
            {
                removed = Some(group.remove(index));
            }
            // Un instant sans région ne reste pas dans l'index.
            !group.is_empty()
        });
        removed
    }

    /// Les régions par instant de début croissant ; au même début, dans
    /// l'ordre d'insertion.
    pub fn iter(&self) -> Flatten<Values<'_, Timecode, Vec<Region>>> {
        self.by_start.values().flatten()
    }

    /// Le même ordre que [`Regions::iter`], la collection consommée.
    pub(crate) fn into_sorted(self) -> impl Iterator<Item = Region> {
        self.by_start.into_values().flatten()
    }

    /// Chaque identifiant ne désigne qu'une région : ce que [`Regions::insert`]
    /// garde pas à pas, prouvé sur l'état entier.
    ///
    /// # Errors
    ///
    /// [`Error::DuplicateRegion`] nommant le premier identifiant porté deux fois.
    pub fn check_invariants(&self) -> Result<(), Error> {
        let mut seen = BTreeSet::new();
        self.iter()
            .find(|region| !seen.insert(region.id))
            .map_or(Ok(()), |twin| Err(Error::DuplicateRegion { id: twin.id }))
    }
}

impl<'a> IntoIterator for &'a Regions {
    type Item = &'a Region;
    type IntoIter = Flatten<Values<'a, Timecode, Vec<Region>>>;

    fn into_iter(self) -> Self::IntoIter {
        self.iter()
    }
}

#[cfg(test)]
mod tests;
