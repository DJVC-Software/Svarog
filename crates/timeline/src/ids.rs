//! Identifiants opaques du domaine et le générateur qui les produit.
//!
//! Le domaine ne connaît ni chemin ni fichier : un média, un clip, une piste,
//! un calque, un marqueur, une région, un groupe de liens sont désignés par
//! un `u64` sous un type distinct (docs/INGENIERIE.md § 3.4). Les
//! identifiants sortent d'un [`IdGen`] que la timeline possède et transmet
//! aux opérations qui créent des entités : aucun compteur global, deux
//! timelines construites de la même façon portent les mêmes identifiants.
//! Un fichier peut porter un identifiant que le générateur n'a pas servi ;
//! `served` dit ce que le générateur en sait.

use std::fmt;

use serde::{Deserialize, Serialize};

use crate::error::Error;

mod served;

/// Famille d'identifiants que [`IdGen::fresh`] sait produire.
///
/// Scellée : les sept types de ce module, rien d'autre. Deux familles ne se
/// comparent pas, le compilateur le refuse. Les mêmes lignes compilent dans
/// l'exemple de [`IdGen`] : seule la comparaison est en cause.
///
/// ```compile_fail,E0308
/// use svarog_timeline::{ClipId, Error, IdGen, TrackId};
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// let clip: ClipId = ids.fresh()?;
/// let track: TrackId = ids.fresh()?;
/// let _ = clip == track;
/// # Ok(())
/// # }
/// ```
pub trait Id: Copy + Eq + Ord + std::hash::Hash + sealed::Sealed {}

mod sealed {
    /// Seul [`IdGen`](super::IdGen) construit un identifiant : le trait reste
    /// privé pour que la valeur brute ne circule pas dans les signatures.
    pub trait Sealed {
        fn from_raw(raw: u64) -> Self;
    }
}

/// Sept déclarations identiques, et l'union des sept : la macro évite de
/// laisser une famille dériver des autres (docs/INGENIERIE.md § 3.4,
/// ≥ 3 sites).
macro_rules! ids {
    ($($(#[$doc:meta])* $name:ident as $family:ident),+ $(,)?) => {
        $(
            $(#[$doc])*
            ///
            /// Sérialisé comme l'entier qu'il enveloppe.
            #[derive(
                Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize,
            )]
            #[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
            #[serde(transparent)]
            pub struct $name(u64);

            impl sealed::Sealed for $name {
                fn from_raw(raw: u64) -> Self {
                    Self(raw)
                }
            }

            impl Id for $name {}

            impl From<$name> for AnyId {
                fn from(id: $name) -> Self {
                    Self::$family(id)
                }
            }
        )+

        /// Un identifiant de n'importe quelle famille : ce qu'un rapport
        /// nomme quand sa règle vaut pour toutes
        /// ([`ViolationKind::IdAboveGenerator`](crate::ViolationKind::IdAboveGenerator)).
        ///
        /// S'affiche comme l'identifiant qu'il enveloppe : `ClipId(3)`.
        #[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
        pub enum AnyId {
            $(
                $(#[$doc])*
                $family($name),
            )+
        }

        impl AnyId {
            /// La valeur brute, commune aux sept familles : ce que le
            /// générateur compare à son prochain identifiant.
            fn raw(self) -> u64 {
                match self {
                    $(Self::$family(id) => id.0,)+
                }
            }
        }

        impl fmt::Display for AnyId {
            fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
                match self {
                    $(Self::$family(id) => write!(f, "{id:?}"),)+
                }
            }
        }
    };
}

ids! {
    /// Média référencé par la timeline ([`MediaRef`](crate::MediaRef)).
    MediaId as Media,
    /// Clip posé sur une piste.
    ClipId as Clip,
    /// Piste de la timeline.
    TrackId as Track,
    /// Calque texte.
    LayerId as Layer,
    /// Marqueur posé sur la timeline.
    MarkerId as Marker,
    /// Région délimitée sur la timeline.
    RegionId as Region,
    /// Groupe de clips liés ([`LinkGroup`](crate::LinkGroup)).
    LinkGroupId as LinkGroup,
}

/// Générateur d'identifiants, possédé par la timeline et injecté là où l'on
/// crée des entités.
///
/// Un seul compteur pour les sept familles : une valeur ne désigne qu'une
/// entité, toutes familles confondues, ce qui rend un journal ou un fichier
/// lisible sans ambiguïté. Le premier identifiant vaut `0`.
///
/// Sérialisé par son prochain identifiant, `{"next": n}`, et non redérivé
/// du plus grand identifiant porté : les médias tirent le leur d'ici sans
/// vivre dans la timeline, et un identifiant retiré ne ressert jamais, même
/// après un passage par un fichier.
///
/// ```
/// use svarog_timeline::{ClipId, Error, IdGen, TrackId};
///
/// # fn main() -> Result<(), Error> {
/// let mut ids = IdGen::new();
/// let clip: ClipId = ids.fresh()?;
/// let track: TrackId = ids.fresh()?;
/// assert_eq!(format!("{clip:?} {track:?}"), "ClipId(0) TrackId(1)");
/// # Ok(())
/// # }
/// ```
// Ni `Clone` ni égalité : deux copies d'un générateur serviraient les mêmes
// identifiants, et rien ne compare deux générateurs.
#[derive(Debug, Default, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct IdGen {
    next: u64,
}

impl IdGen {
    /// Générateur neuf : son premier identifiant vaut `0`.
    #[must_use]
    pub const fn new() -> Self {
        Self { next: 0 }
    }

    /// Identifiant jamais servi, dans la famille demandée par le type attendu.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants : aucun
    /// rebouclage silencieux, qui rendrait deux entités indiscernables.
    pub fn fresh<T: Id>(&mut self) -> Result<T, Error> {
        let raw = self.next;
        self.next = raw.checked_add(1).ok_or(Error::IdsExhausted)?;
        Ok(T::from_raw(raw))
    }

    /// Un générateur qui ne sert aucun de `taken` : la timeline de travail
    /// qu'un bloc imbriqué monte pour se rendre (SV-525, `nest.rs`), dont
    /// les clips gardent leurs identifiants.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] si l'un d'eux est le dernier possible.
    pub(crate) fn beyond(taken: impl IntoIterator<Item = AnyId>) -> Result<Self, Error> {
        let next = taken.into_iter().map(AnyId::raw).max();
        let next = next.map_or(Some(0), |last| last.checked_add(1));
        Ok(Self {
            next: next.ok_or(Error::IdsExhausted)?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use serde::de::value::{Error as ValueError, U64Deserializer};

    use super::*;

    type TestResult = Result<(), Error>;

    #[test]
    fn each_call_gives_a_fresh_identifier() -> TestResult {
        let mut ids = IdGen::new();
        let first: ClipId = ids.fresh()?;
        let second: ClipId = ids.fresh()?;
        assert_ne!(first, second);
        assert!(first < second, "l'ordre suit l'ordre de création");
        Ok(())
    }

    #[test]
    fn the_counter_is_shared_by_all_families() -> TestResult {
        let mut ids = IdGen::new();
        let media: MediaId = ids.fresh()?;
        let track: TrackId = ids.fresh()?;
        let clip: ClipId = ids.fresh()?;
        assert_eq!(
            format!("{media:?} {track:?} {clip:?}"),
            "MediaId(0) TrackId(1) ClipId(2)"
        );
        Ok(())
    }

    #[test]
    fn two_generators_are_independent_and_alike() -> TestResult {
        let mut left = IdGen::new();
        let mut right = IdGen::default();
        let _: LayerId = left.fresh()?;
        let from_left: MarkerId = left.fresh()?;
        let from_right: MarkerId = right.fresh()?;
        assert_eq!(
            from_right,
            MarkerId(0),
            "le second générateur repart de zéro"
        );
        assert_ne!(from_left, from_right);
        Ok(())
    }

    #[test]
    fn the_generator_runs_out_instead_of_wrapping() -> TestResult {
        let mut ids = IdGen { next: u64::MAX - 1 };
        assert_eq!(ids.fresh::<ClipId>()?, ClipId(u64::MAX - 1));
        assert_eq!(ids.fresh::<ClipId>(), Err(Error::IdsExhausted));
        assert_eq!(
            ids.fresh::<TrackId>(),
            Err(Error::IdsExhausted),
            "l'épuisement est définitif"
        );
        Ok(())
    }

    #[test]
    fn an_identifier_deserializes_from_a_bare_integer() -> Result<(), ValueError> {
        let deserializer = U64Deserializer::<ValueError>::new(7);
        assert_eq!(ClipId::deserialize(deserializer)?, ClipId(7));
        Ok(())
    }

    #[test]
    fn the_generator_resumes_where_it_stopped_after_json() -> Result<(), Box<dyn StdError>> {
        let mut ids = IdGen::new();
        let _: ClipId = ids.fresh()?;
        let _: TrackId = ids.fresh()?;
        let json = serde_json::to_string(&ids)?;
        assert_eq!(json, r#"{"next":2}"#);
        let mut read: IdGen = serde_json::from_str(&json)?;
        assert_eq!(read.fresh::<MarkerId>()?, MarkerId(2), "rien ne ressert");
        let refused = serde_json::from_str::<IdGen>(r#"{"next":2,"last":1}"#);
        assert!(
            refused.is_err_and(|error| error.to_string().starts_with("unknown field `last`")),
            "un champ inconnu n'est pas ignoré en silence"
        );
        Ok(())
    }
}
