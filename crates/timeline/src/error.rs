//! Règles du domaine et leur violation (docs/INGENIERIE.md § 2.4), une variante par règle,
//! nommée par elle, et une seule ; le calcul qu'un débordement nomme est dans `operation`, et
//! chaque famille de règles a son sous-enum (`grid`, `layer`, `links`, `parse`, `history`…).

use std::num::NonZeroU32;

use crate::ids::{ClipId, MarkerId, MediaId, RegionId, TrackId};
use crate::ratio::Ratio;
use crate::timecode::Timecode;
use crate::track::TrackKind;
use crate::trim::Edge;

mod grid;
mod history;
mod layer;
mod links;
mod name;
mod nest;
mod operation;
mod parse;
#[cfg(test)]
mod tests;
mod text;

pub use self::grid::GridError;
pub use self::history::HistoryError;
pub use self::layer::LayerError;
pub use self::links::LinkError;
pub use self::name::NameError;
pub use self::nest::NestError;
pub use self::operation::Operation;
pub use self::parse::ParseError;
pub use self::text::TextError;

/// Règle violée par une opération du domaine.
///
/// Les messages sont en français, sans point final, et nomment les
/// identifiants que la variante porte ; ils montrent la fraction exacte
/// (`Debug`), pas la forme horaire : c'est la fraction qui explique le refus.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum Error {
    /// Un dénominateur nul ne définit aucune valeur.
    #[error("dénominateur nul")]
    ZeroDenominator,
    /// Une image sans largeur ou sans hauteur ne se rend pas.
    #[error("résolution nulle : {width}x{height}")]
    ZeroResolution {
        /// Largeur reçue, en pixels.
        width: u32,
        /// Hauteur reçue, en pixels.
        height: u32,
    },
    /// Le résultat sort de `i64`, ou le dénominateur commun de `u32` : aucun
    /// débordement silencieux (ADR 0003).
    #[error("{operation} : résultat hors de l'étendue de Timecode")]
    Overflow {
        /// Calcul qui a débordé, avec ses opérandes.
        operation: Operation,
    },
    /// Deux clips d'une même piste partagent un instant : une piste joue une
    /// source à la fois (docs/INGENIERIE.md § 3.5).
    #[error("piste {track:?} : les clips {a:?} et {b:?} se chevauchent")]
    Overlap {
        /// Piste qui porte les deux clips.
        track: TrackId,
        /// Clip déjà en place.
        a: ClipId,
        /// Clip qui empiète sur `a`.
        b: ClipId,
    },
    /// Un intervalle sans instant ne délimite rien : sa durée est strictement
    /// positive (ADR 0003). La durée d'une transition suit la même règle.
    #[error("intervalle vide : durée {duration:?} s")]
    EmptyRange {
        /// Durée refusée.
        duration: Timecode,
    },
    /// Le générateur a servi ses `2^64 − 1` identifiants : aucun rebouclage
    /// silencieux, qui rendrait deux entités indiscernables.
    #[error("identifiants épuisés")]
    IdsExhausted,
    /// Un rapport est une vitesse ou une proportion : négatif, il lirait la
    /// source à rebours, hors du MVP, ou sortirait de l'image.
    #[error("rapport {num}/{den} négatif")]
    NegativeRatio {
        /// Numérateur refusé, tel que reçu.
        num: i64,
        /// Dénominateur, tel que reçu.
        den: NonZeroU32,
    },
    /// Une vitesse nulle figerait la source sans borner le clip : son
    /// intervalle sur la piste n'existe pas.
    #[error("vitesse nulle")]
    ZeroSpeed,
    /// Un identifiant désigne un seul marqueur : en accepter un second sous le
    /// même identifiant rendrait le retrait par identifiant ambigu.
    #[error("marqueur {id:?} déjà présent")]
    DuplicateMarker {
        /// Identifiant déjà porté par un marqueur de la collection.
        id: MarkerId,
    },
    /// La position d'un calque est une proportion de la largeur et de la
    /// hauteur : chaque coordonnée dans `[0, 1]`, jamais au-delà du bord.
    #[error("position ({x:?}, {y:?}) hors de l'image")]
    PositionOutOfImage {
        /// Fraction de la largeur, telle que reçue.
        x: Ratio,
        /// Fraction de la hauteur, telle que reçue.
        y: Ratio,
    },
    /// Une transition se pose sur une coupe : l'instant où un clip finit et
    /// où le suivant commence. Ailleurs, il n'y a rien à fondre.
    #[error("piste {track:?} : aucune coupe en {at:?} s")]
    NoCutAt {
        /// Piste où la coupe est cherchée.
        track: TrackId,
        /// Instant qui n'est pas une coupe.
        at: Timecode,
    },
    /// Une transition fond deux clips l'un dans l'autre : plus longue que le
    /// plus court des deux, elle en déborderait.
    #[error("transition en {at:?} s : durée au plus {max:?} s")]
    TransitionTooLong {
        /// Coupe où la transition est posée.
        at: Timecode,
        /// Durée timeline du plus court des deux clips.
        max: Timecode,
    },
    /// Les fondus d'un clip tiennent dans sa durée, sans durée négative.
    #[error("clip {clip:?} : fondus de 0 à {max:?} s à eux deux")]
    FadesTooLong {
        /// Clip refusé.
        clip: ClipId,
        /// Sa durée sur la piste.
        max: Timecode,
    },
    /// Une piste est typée : on n'y pose que ce qui lui correspond.
    #[error("piste {track:?} de nature {kind:?} : {expected:?} attendue")]
    WrongTrackKind {
        /// Piste refusée.
        track: TrackId,
        /// Sa nature.
        kind: TrackKind,
        /// Nature que l'écriture exigeait.
        expected: TrackKind,
    },
    /// Une écriture désigne une piste par son identifiant : absente de la
    /// timeline, il n'y a rien où écrire.
    #[error("piste {track:?} inconnue")]
    UnknownTrack {
        /// Identifiant qu'aucune piste ne porte.
        track: TrackId,
    },
    /// Une piste ne baisse pas sous elle-même (SV-414).
    #[error("piste {track:?} : ducking sous elle-même")]
    SelfDuck {
        /// La piste qui le demandait.
        track: TrackId,
    },
    /// Un identifiant désigne un seul clip : l'index par identifiant de la
    /// timeline ne saurait en retrouver deux.
    #[error("clip {id:?} déjà présent")]
    DuplicateClip {
        /// Identifiant déjà porté par un clip d'une piste.
        id: ClipId,
    },
    /// Un identifiant désigne une seule région : en accepter une seconde
    /// sous le même identifiant rendrait le retrait par identifiant ambigu.
    #[error("région {id:?} déjà présente")]
    DuplicateRegion {
        /// Identifiant déjà porté par une région de la collection.
        id: RegionId,
    },
    /// L'index par identifiant de la timeline reflète les pistes : chaque
    /// clip posé y figure à sa place, et il ne désigne rien d'autre.
    #[error("clip {clip:?} : l'index par identifiant et les pistes se contredisent")]
    ClipIndexMismatch {
        /// Clip que l'index et les pistes ne placent pas au même endroit.
        clip: ClipId,
    },
    /// Couper un clip demande un instant strictement à l'intérieur de son
    /// intervalle : sur son début ou sa fin, une moitié serait vide.
    #[error("clip {clip:?} : {at:?} s est une borne")]
    AtBoundary {
        /// Clip dont `at` est le début ou la fin.
        clip: ClipId,
        /// Instant refusé.
        at: Timecode,
    },
    /// Une opération sur le clip qui joue sous un instant demande qu'il y
    /// en ait un : dans un trou, avant le premier, après le dernier, rien.
    #[error("piste {track:?} : aucun clip en {at:?} s")]
    NoClipAt {
        /// Piste où le clip est cherché.
        track: TrackId,
        /// Instant sous lequel aucun clip ne joue.
        at: Timecode,
    },
    /// Un identifiant désigne une seule piste : `add_track` en tire un neuf,
    /// et un fichier n'en fait pas porter deux.
    #[error("piste {id:?} déjà présente")]
    DuplicateTrack {
        /// Identifiant déjà porté par une piste de la timeline.
        id: TrackId,
    },
    /// Une piste verrouillée est à l'abri du montage : une opération
    /// d'édition la refuse tant qu'on ne l'a pas déverrouillée.
    #[error("piste {track:?} verrouillée")]
    TrackLocked {
        /// Piste que son verrou protège.
        track: TrackId,
    },
    /// Une opération désigne un clip par son identifiant sur une piste : si
    /// elle ne le porte pas — ailleurs, ou nulle part —, il n'y a rien où opérer.
    #[error("clip {clip:?} absent de la piste {track:?}")]
    ClipNotOnTrack {
        /// Piste où le clip est cherché.
        track: TrackId,
        /// Identifiant qu'aucun clip de la piste ne porte.
        clip: ClipId,
    },
    /// Sans ripple, rien ne bouge autour du clip rogné : une borne étendue
    /// jusque dans un voisin le ferait chevaucher, ce qu'une piste refuse.
    #[error("clip {clip:?} : le voisin {with:?} bloque")]
    Collision {
        /// Clip dont la borne est déplacée.
        clip: ClipId,
        /// Voisin que la borne déplacée rencontrerait.
        with: ClipId,
    },
    /// La source d'un clip se lit dans `[0, durée du média)` : avant zéro ou
    /// après sa durée, il n'y a rien à jouer. [`Clip::new`](crate::Clip::new)
    /// la tient à la construction ; rogner ou glisser la source d'un clip
    /// posé la tient de même.
    #[error("clip {clip:?} : la source sort du média {media:?}")]
    SourceExhausted {
        /// Clip dont la source est épuisée.
        clip: ClipId,
        /// Média dont la durée borne la source.
        media: MediaId,
    },
    /// Une opération désigne un clip par son identifiant : absent de
    /// l'index de la timeline, il n'y a rien à rogner.
    #[error("clip {clip:?} inconnu")]
    UnknownClip {
        /// Identifiant qu'aucun clip posé ne porte.
        clip: ClipId,
    },
    /// Une opération qui borne la source d'un clip reçoit son média, que la
    /// timeline ne garde pas : un autre ne dirait rien de ce qu'il peut jouer.
    #[error("clip {clip:?} du média {expected:?} : {media:?} reçu")]
    WrongMedia {
        /// Clip dont la source est bornée.
        clip: ClipId,
        /// Média reçu.
        media: MediaId,
        /// Média du clip.
        expected: MediaId,
    },
    /// Glisser un clip étend un voisin et rogne l'autre : il lui en faut deux.
    #[error("clip {clip:?} : aucun voisin côté {edge:?}")]
    NoNeighbour {
        /// Clip à faire glisser.
        clip: ClipId,
        /// Côté sans voisin : `In` avant le clip, `Out` après.
        edge: Edge,
    },
    /// Borner une source par un catalogue exige que le média du clip y figure.
    #[error("clip {clip:?} : média {media:?} absent du catalogue")]
    UnknownMedia {
        /// Clip dont la source est bornée.
        clip: ClipId,
        /// Média qu'aucune référence du catalogue ne porte.
        media: MediaId,
    },
    /// Règle de la grille violée : le message est celui de la règle.
    #[error(transparent)]
    Grid(#[from] GridError),
    /// Règle d'un calque parmi les autres violée, dite par son message.
    #[error(transparent)]
    Layer(#[from] LayerError),
    /// Règle d'un groupe de liens violée : le message est celui de la règle.
    #[error(transparent)]
    Link(#[from] LinkError),
    /// Forme écrite refusée à la relecture : le message est celui de la règle.
    #[error(transparent)]
    Parse(#[from] ParseError),
    /// Règle de l'historique violée : le message est celui de la règle.
    #[error(transparent)]
    History(#[from] HistoryError),
    /// Règle du contenu d'un calque texte violée, dite par son message.
    #[error(transparent)]
    Text(#[from] TextError),
    /// Un nom de piste qui ne désigne pas une piste et une seule.
    #[error(transparent)]
    Name(#[from] NameError),
    /// Règle d'un bloc imbriqué violée (SV-525).
    #[error(transparent)]
    Nest(#[from] NestError),
}
