//! La racine du domaine : réglages, pistes, marqueurs, régions, et le
//! générateur d'identifiants qui les nomme.
//!
//! La timeline possède l'[`IdGen`] : chaque entité créée en tire son
//! identifiant, et deux timelines construites de la même façon portent les
//! mêmes. Elle tient aussi un index par identifiant de clip vers sa piste et
//! son instant de début, pour qu'un retrait ou une opération par identifiant
//! (SV-034 à SV-037) coûte O(log n) et non un parcours des pistes ; l'index
//! n'est écrit que par les opérations de la timeline, jamais reconstruit.
//! Elle porte enfin les groupes de clips liés (SV-038), qu'une opération
//! sur l'un d'eux touche tous ensemble.
//!
//! Les opérations vivent dans les sous-modules, par responsabilité :
//! `settings` valide les réglages, `tracks` ajoute, retrouve et retire une
//! piste, `clips` pose et retire un clip, `layers` pose et remplace un calque
//! et le retrouve par son identifiant, `frames` tient la
//! grille de la cadence, `split` en scinde un, `shift`
//! recule une piste depuis un instant, `insert` pose un clip en reculant
//! ce qui suit, `overwrite` en pose un à la place de ce qu'il recouvre,
//! `trim` déplace une borne d'un clip, `playback` l'active, le désactive
//! ou change sa vitesse, `remove` en retire un en refermant
//! le trou, retire un intervalle d'une piste en le laissant ou de toutes
//! les pistes en le refermant, `reposition` déplace un clip ou le fait
//! glisser, `links` lie et délie des clips, `query` lit ce qui occupe la
//! place, les clips sous un instant et les trous d'une piste, `segments`
//! découpe le rendu par ensemble de clips actifs, `annotations` donne
//! accès aux marqueurs et aux régions, `index` tient la table par
//! identifiant, `invariants` prouve l'état entier, `serialize` relit une
//! timeline écrite et reconstruit l'index — avec ses règles, ou sans
//! elles pour que `validate` rapporte tout ce qu'un fichier viole et
//! `repair` rogne au plus court —, `snapshot` garde des pistes et les
//! remet, pour que l'historique (`editor`) défasse ce dont l'inverse
//! exact ne se calcule pas simplement, et `property` tient sous
//! `proptest` que toute séquence d'opérations les garde tous.

use std::cmp::max;

use serde::{Deserialize, Serialize};

use crate::error::Error;
use crate::ids::{Id, IdGen};
use crate::marker::Markers;
use crate::master::Master;
use crate::region::Regions;
use crate::timecode::Timecode;
use crate::track::Track;

use self::index::ClipIndex;
use self::links::Links;
pub use self::settings::TimelineSettings;

#[cfg(test)]
mod reference;

mod annotations;
mod clips;
mod frames;
mod heard;
mod index;
mod insert;
mod invariants;
mod layers;
mod links;
mod master;
mod nest;
mod overwrite;
// `pub(crate)` : l'historique (`editor`) lit ce qu'une vitesse a remplacé.
pub(crate) mod playback;
#[cfg(test)]
mod property;
mod query;
mod remove;
mod repair;
mod reposition;
mod segments;
mod serialize;
mod settings;
mod shift;
// `pub(crate)` : l'historique (`editor`) prend et remet des instantanés.
pub(crate) mod snapshot;
mod split;
mod tracks;
mod trim;
mod validate;

pub use self::insert::Insertion;
pub use self::links::LinkGroup;
pub use self::nest::Nesting;
pub use self::reposition::Move;
pub use self::segments::Segment;
pub use self::serialize::Unvalidated;
pub use self::trim::{Trim, TrimMode};

/// La timeline : des pistes ordonnées, des marqueurs, des régions, des
/// groupes de clips liés.
///
/// Ni `Clone` ni égalité : elle porte le générateur d'identifiants, dont deux
/// copies serviraient les mêmes identifiants. Les pistes se lisent par
/// [`Timeline::tracks`] et [`Timeline::track`], s'écrivent par
/// [`Timeline::track_mut`] pour tout sauf leurs clips, que seuls
/// [`Timeline::add_clip`] et [`Timeline::remove_clip`] posent et retirent,
/// et dont [`Timeline::split`], [`Timeline::insert`],
/// [`Timeline::overwrite`], [`Timeline::trim`], [`Timeline::ripple_delete`],
/// [`Timeline::lift`], [`Timeline::extract`], [`Timeline::move_clip`],
/// [`Timeline::slip`] et [`Timeline::slide`] se composent. Des clips liés
/// ([`Timeline::link`]) suivent ensemble la scission, le déplacement, le
/// rognage et le glissement de source de l'un d'eux.
///
/// S'écrit champ à champ, sans l'index, que la relecture reconstruit depuis
/// les pistes avant de prouver les invariants (`timeline/serialize.rs`) —
/// ou sans les prouver ([`Unvalidated`]), pour que [`Timeline::validate`]
/// les rapporte tous et [`Timeline::repair`] rogne au plus court.
///
/// ```
/// use std::num::NonZeroU32;
///
/// use svarog_timeline::{
///     Clip, ClipId, Error, FrameRate, LinkError, LinkGroup, LinkGroupId, MediaId, Ratio,
///     TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
/// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
/// let mut timeline = Timeline::new(settings);
/// let video = timeline.add_track(TrackKind::Video, "V1")?;
/// let audio = timeline.add_track(TrackKind::Audio, "A1")?;
/// // Image et son d'une même prise : 4 s du même média, posées à 1 s sur
/// // chaque piste. Chaque identifiant vient du générateur de la timeline,
/// // dans la famille que le type attendu demande.
/// let take: MediaId = timeline.fresh()?;
/// let mut clips: Vec<ClipId> = Vec::new();
/// for track in [video, audio] {
///     let clip = Clip {
///         id: timeline.fresh()?,
///         media: take,
///         source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(4, 1)?)?,
///         position: Timecode::new(1, 1)?,
///         speed: Ratio::default(),
///         enabled: true,
///         volume: svarog_timeline::Volume::UNITY,
///         fade_in: Timecode::ZERO,
///         fade_out: Timecode::ZERO,
///         pan: svarog_timeline::Pan::CENTER,
///         effects: svarog_timeline::ClipEffects::NEUTRAL,
///         transform: svarog_timeline::Transform::IDENTITY,
///         color: svarog_timeline::ColorGrade::NEUTRAL,
///         motion: svarog_timeline::Motion::STILL,
///         video_effects: svarog_timeline::VideoEffects::NEUTRAL,
///         reverse: false,
///         freeze: false,
///         extension_effects: Vec::new(),
///         stabilization: svarog_timeline::Stabilization::OFF,
///     };
///     clips.push(clip.id);
///     timeline.add_clip(track, clip)?;
/// }
/// assert_eq!(timeline.duration(), Timecode::new(5, 1)?);
/// assert_eq!(timeline.gaps(video)?.len(), 1, "le trou avant 1 s");
/// // Liés, image et son se scindent ensemble ; les moitiés gauches gardent
/// // le groupe, les droites en forment un neuf.
/// let group: LinkGroupId = timeline.link(&clips)?;
/// let (left, right) = timeline.split(video, Timecode::new(3, 1)?)?;
/// assert_eq!(timeline.clips_at(Timecode::new(3, 1)?).count(), 2);
/// assert_eq!(timeline.link_of(left).map(LinkGroup::id), Some(group));
/// assert!(timeline.link_of(right).is_some_and(|new| new.id() != group));
/// // Délié, un clip ne suit plus rien ; le délier encore est un refus nommé.
/// timeline.unlink(right)?;
/// assert_eq!(timeline.link_of(right), None);
/// let again = timeline.unlink(right);
/// assert!(matches!(again, Err(Error::Link(LinkError::NotLinked { .. }))));
/// // Retirer la moitié gauche referme le trou : la droite avance de 2 s.
/// timeline.ripple_delete(video, left)?;
/// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
/// assert_eq!(track.clip_at(Timecode::new(1, 1)?).map(|clip| clip.id), Some(right));
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Serialize, Deserialize)]
#[serde(try_from = "crate::timeline::serialize::Stored")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    schemars(with = "crate::timeline::serialize::Stored")
)]
pub struct Timeline {
    settings: TimelineSettings,
    // Dans l'ordre d'empilement : la première est au fond.
    tracks: Vec<Track>,
    markers: Markers,
    regions: Regions,
    // Chaque membre est posé, et deux membres d'un groupe ne partagent
    // pas de piste : `link` le juge avant d'écrire, et un clip qui quitte
    // la timeline quitte son groupe.
    links: Links,
    // Tu quand il est vide : un projet sans master s'écrit comme avant.
    #[serde(skip_serializing_if = "Master::is_off")]
    master: Master,
    ids: IdGen,
    // Reflète les clips des pistes : `add_clip`, `take_clip`,
    // `remove_track`, le recul de `shift`, l'avance de `remove` et la
    // remise de `snapshot` sont ses seuls écrivains.
    #[serde(skip_serializing)]
    index: ClipIndex,
}

impl Timeline {
    /// Timeline vide : aucune piste, aucun marqueur, aucune région, aucun
    /// lien, et un générateur d'identifiants neuf.
    #[must_use]
    pub fn new(settings: TimelineSettings) -> Self {
        Self {
            settings,
            tracks: Vec::new(),
            markers: Markers::new(),
            regions: Regions::new(),
            links: Links::default(),
            master: Master::OFF,
            ids: IdGen::new(),
            index: ClipIndex::default(),
        }
    }

    /// Réglages fixés à la construction.
    #[must_use]
    pub const fn settings(&self) -> TimelineSettings {
        self.settings
    }

    /// Identifiant jamais servi, dans la famille demandée par le type
    /// attendu : c'est ici qu'un clip, un média, un calque, un marqueur ou
    /// une région prend le sien avant d'être posé.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants.
    pub fn fresh<T: Id>(&mut self) -> Result<T, Error> {
        self.ids.fresh()
    }

    /// Le générateur lui-même, prêté à qui crée une entité hors de la
    /// timeline sans savoir d'avance s'il en consommera un — l'index des
    /// médias, qui rend son identifiant à un contenu déjà indexé sans en
    /// tirer, et que [`Timeline::fresh`] obligerait donc à en gaspiller un
    /// à chaque import.
    ///
    /// Il n'y en a qu'un par projet : la timeline le porte, le fichier
    /// l'écrit avec elle, et un second compteur servirait les mêmes
    /// valeurs. Le remettre en deçà de ce qu'un état porte ne passe pas
    /// inaperçu — [`Timeline::validate`] nomme chaque identifiant que le
    /// générateur n'a pas servi
    /// ([`ViolationKind::IdAboveGenerator`](crate::ViolationKind::IdAboveGenerator)).
    pub const fn ids_mut(&mut self) -> &mut IdGen {
        &mut self.ids
    }

    /// Fin du dernier clip ou calque, toutes pistes confondues ; zéro sur
    /// une timeline vide, et jamais moins : ce qui est posé avant zéro ne
    /// compte pas en négatif.
    #[must_use]
    pub fn duration(&self) -> Timecode {
        let end = self.tracks.iter().filter_map(Track::end).max();
        max(end.unwrap_or(Timecode::ZERO), Timecode::ZERO)
    }
}

// Les aides sont `pub(super)` : les sous-modules testent la même timeline
// avec les mêmes clips. `pub(crate)` pour le module : le pas de trame que
// les tirages des propriétés suivent (SV-266) se lit aussi de `editor`.
#[cfg(test)]
pub(crate) mod tests;
