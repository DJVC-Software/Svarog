//! Ce qu'une timeline viole, rapporté en entier : chaque faute, où elle
//! est, quels clips elle nomme.
//!
//! Une [`Error`](crate::Error) est un refus : la première règle qu'une
//! écriture ou une relecture rencontre, et rien n'est écrit. Une
//! [`Violation`] est un constat sur un état qui existe déjà — une timeline
//! lue sans ses règles ([`Unvalidated`](crate::Unvalidated)), ou écrite
//! hors des opérations — et
//! [`Timeline::validate`](crate::Timeline::validate) les rend toutes, pour
//! que l'appelant décide : réparer ([`Timeline::repair`](crate::Timeline::repair)),
//! montrer, refuser. Un type à part, pas une variante d'`Error` : un rapport
//! n'est pas un refus.

use crate::frame_rate::FrameRate;
use crate::ids::{AnyId, ClipId, LayerId, LinkGroupId, MediaId, TrackId};
use crate::timecode::Timecode;

mod display;

/// Une règle violée, située : la piste et les clips qu'elle nomme, puis la
/// règle.
///
/// `track` est la piste où la faute est ; `None` pour ce qui vit hors des
/// pistes, un lien dont un membre manque, un marqueur. `clips` nomme les
/// clips en cause, par instant de début croissant quand ils sont deux ;
/// vide quand la règle ne porte sur aucun clip. Le message dit tout cela
/// en une phrase, comme celui d'une `Error`.
///
/// Aucune opération n'en produit : une violation vient d'un fichier relu
/// sans ses règles. Ici, deux clips de 4 s posés à 0 s et à 2 s sur la
/// même piste (`serde_json` est celui des tests ; le format de fichier
/// appartient à `project`) :
///
/// ```
/// use svarog_timeline::{Repair, Timeline, Unvalidated, ViolationKind};
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let json = r#"{
///   "settings": { "time_base": 48000, "frame_rate": "25/1", "resolution": [1920, 1080] },
///   "tracks": [{
///     "id": 0, "kind": "Video", "name": "V1", "muted": false, "locked": false,
///     "clips": [
///       { "id": 1, "media": 2, "source": { "start": "0/1", "duration": "4/1" },
///         "position": "0/1", "speed": "1/1", "enabled": true },
///       { "id": 3, "media": 4, "source": { "start": "0/1", "duration": "4/1" },
///         "position": "2/1", "speed": "1/1", "enabled": true }
///     ],
///     "transitions": {}, "layers": []
///   }],
///   "markers": [], "regions": [], "links": [], "ids": { "next": 5 }
/// }"#;
/// // Avec ses règles, la lecture refuse à la première faute.
/// assert!(serde_json::from_str::<Timeline>(json).is_err());
/// // Sans elles, la timeline entre telle quelle et `validate` nomme tout.
/// let unvalidated: Unvalidated = serde_json::from_str(json)?;
/// let mut timeline = Timeline::try_from(unvalidated)?;
/// let violations = timeline.validate();
/// assert_eq!(violations.len(), 1);
/// assert_eq!(violations[0].kind, ViolationKind::Overlap);
/// assert_eq!(
///     violations[0].to_string(),
///     "piste TrackId(0) : les clips ClipId(1) et ClipId(3) se chevauchent"
/// );
/// // Réparer rogne au plus court : le second clip commence à la fin du premier.
/// let repairs = timeline.repair()?;
/// assert!(matches!(repairs[..], [Repair::ClipTrimmed { .. }]));
/// assert!(timeline.validate().is_empty());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Violation {
    /// Piste où la faute est, s'il y en a une.
    pub track: Option<TrackId>,
    /// Clips en cause.
    pub clips: Vec<ClipId>,
    /// Règle violée.
    pub kind: ViolationKind,
}

/// Règle qu'une [`Violation`] constate.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ViolationKind {
    /// Les deux clips nommés partagent un instant de la piste.
    Overlap,
    /// Deux calques de la piste partagent un instant.
    LayerOverlap {
        /// Calque qui commence le premier.
        a: LayerId,
        /// Calque qui empiète sur `a`.
        b: LayerId,
    },
    /// La source du clip nommé commence avant zéro ou finit après la durée
    /// de son média. La fin ne se juge qu'avec un catalogue
    /// ([`Timeline::validate_with`](crate::Timeline::validate_with)).
    ClipOutOfMedia {
        /// Média que le clip joue.
        media: MediaId,
    },
    /// La transition posée sur la coupe déborde du plus court des deux
    /// clips nommés.
    TransitionTooLong {
        /// Coupe où la transition est posée.
        at: Timecode,
        /// Durée timeline du plus court des deux clips.
        max: Timecode,
    },
    /// Une transition est posée à un instant où aucun clip ne finit ou où
    /// aucun ne commence : rien à fondre.
    TransitionWithoutCut {
        /// Instant qui n'est pas une coupe.
        at: Timecode,
    },
    /// Le groupe nomme un clip que la timeline ne porte pas — `track` est
    /// `None`, le clip est nommé — ou deux membres sur une même piste —
    /// `track` est la piste, les deux sont nommés.
    BrokenLink {
        /// Groupe en cause.
        group: LinkGroupId,
    },
    /// Un identifiant porté que le générateur n'a jamais servi :
    /// [`IdGen::fresh`](crate::IdGen::fresh) le resservirait.
    IdAboveGenerator {
        /// L'identifiant, de quelque famille.
        id: AnyId,
    },
    /// Deux calques, sur une piste ou sur deux, portent le même
    /// identifiant ; `track` est la piste du second.
    DuplicateLayerId {
        /// Identifiant porté deux fois.
        id: LayerId,
    },
    /// Une borne de clip ou de calque tombe entre deux trames de la
    /// timeline : le rendu l'arrondirait, et les arrondis s'ajoutent
    /// (SV-266). Un fichier écrit avant ce ticket se relit à l'identique
    /// et se nomme ici ; les écritures, elles, refusent une telle borne
    /// ([`GridError::OffFrame`](crate::GridError::OffFrame)).
    ///
    /// Le constat porte la **cadence**, comme le refus : c'est le chemin
    /// du projet ancien, celui que l'agent a à réparer, et ni
    /// `timeline_inspect` ni `project_open` ne publient la grille. À
    /// 30000/1001 elle ne se déduit pas de `frame` seul, la fraction se
    /// réduisant.
    OffFrame {
        /// Borne hors trame : la position d'un clip, sa fin, ou une des
        /// deux bornes d'un calque.
        at: Timecode,
        /// Début de la trame qui la contient.
        frame: Timecode,
        /// Cadence de la timeline, celle qui définit la grille.
        rate: FrameRate,
        /// Le calque dont la borne est en cause ; `None` pour un clip,
        /// que `clips` nomme déjà.
        layer: Option<LayerId>,
    },
}
