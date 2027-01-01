//! Piste typée : des clips qui ne se chevauchent jamais, des transitions sur
//! leurs coupes, et, sur une piste `Text`, des calques.
//!
//! Les clips sont indexés par leur instant de début dans un `BTreeMap` : le
//! clip sous un instant se trouve en O(log n), ce que le budget de
//! docs/INGENIERIE.md § 4.2 exige (< 1 ms sur 10 000 clips). Le banc qui le
//! mesure arrive avec SV-046 ; ici, la garantie est celle de la structure.
//! Les transitions sont indexées par l'instant de leur coupe, dans la même
//! base : les deux clips d'une coupe se retrouvent par le même index. Les
//! calques suivent le modèle des clips, dans leur propre index.
//!
//! Les écritures vivent dans les sous-modules, par responsabilité : `clips`
//! pose et retire un clip, `cut` pose et retire une transition, `layers`
//! pose, remplace et retire un calque, `shift` recule ce qui commence à un
//! instant ou après, `close` referme un trou en avançant ce qui le suit,
//! `covered` lit ce qu'un écrasement touche et les transitions qui y survivent,
//! `invariants` prouve l'état entier, `serialize` écrit et relit la piste
//! par ces mêmes écritures — ou sans elles, pour que `validate` rapporte
//! tout ce qu'un fichier viole et `repair` le rogne au plus court. Les
//! écritures de clips, le recul compris, sont réservées à la timeline, qui
//! tient l'index par identifiant.

use std::cmp::max;
use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

use crate::clip::Clip;
use crate::duck::Duck;
use crate::ids::TrackId;
use crate::pan::Pan;
use crate::range::TimeRange;
use crate::text_layer::TextLayer;
use crate::timecode::Timecode;
use crate::transition::Transition;
use crate::volume::Volume;

mod clips;
mod close;
mod covered;
mod cut;
mod invariants;
mod layers;
mod repair;
mod serialize;
// `pub(crate)` : la timeline lit le recul calculé (`Shift`) pour y suivre
// son index, et rejoue `shifted` pour juger une moitié avant de scinder.
pub(crate) mod shift;
mod unvalidated;
mod validate;

pub(crate) use self::covered::{Covered, Kept};
// La timeline relit ses pistes sans leurs règles par cette forme
// (`timeline/serialize.rs`, `Unvalidated`).
pub(crate) use self::serialize::Stored as StoredTrack;

/// Nature d'une piste : ce qu'on y pose doit lui correspondre.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum TrackKind {
    /// Images.
    Video,
    /// Son.
    Audio,
    /// Sous-titres.
    Subtitle,
    /// Calques texte : titres, cartons.
    Text,
}

/// Piste de la timeline.
///
/// `id` et `kind` ne changent pas après la construction : une piste typée
/// reste typée. `name` et `muted` ne portent aucune règle ; `locked` ferme
/// la piste au montage, à commencer par
/// [`Timeline::insert`](crate::Timeline::insert)
/// ([`Error::TrackLocked`](crate::Error::TrackLocked)). Les clips ne
/// s'écrivent que par la timeline ([`Timeline::add_clip`](crate::Timeline::add_clip),
/// qui refuse un chevauchement, et [`Timeline::remove_clip`](crate::Timeline::remove_clip)) ;
/// les transitions, par [`Track::set_transition`], qui exige une coupe,
/// [`Track::remove_transition`] et le retrait d'un des deux clips ; les
/// calques, par [`Timeline::add_layer`](crate::Timeline::add_layer), qui exige
/// une piste `Text`, refuse un chevauchement et une borne hors trame, par
/// [`Timeline::replace_layer`](crate::Timeline::replace_layer), qui refuse
/// de même un chevauchement et une plage déplacée hors trame, et par
/// [`Track::remove_layer`]. En lecture, [`Track::clips`], [`Track::transitions`] et
/// [`Track::layers`] rendent ce que la piste porte, dans son ordre.
/// Sérialisée sans ses index, que la relecture reconstruit par ces mêmes
/// écritures (`track/serialize.rs`).
///
/// ```
/// use std::num::NonZeroU32;
///
/// use svarog_timeline::{
///     Clip, Error, FrameRate, Ratio, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind,
/// };
///
/// # fn main() -> Result<(), Error> {
/// let time_base = NonZeroU32::new(48_000).ok_or(Error::ZeroDenominator)?;
/// let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
/// let mut timeline = Timeline::new(settings);
/// let video = timeline.add_track(TrackKind::Video, "V1")?;
/// // Deux clips de 2 s bout à bout, chacun d'un média à lui.
/// for at in [0, 2] {
///     let clip = Clip {
///         id: timeline.fresh()?,
///         media: timeline.fresh()?,
///         source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?,
///         position: Timecode::new(at, 1)?,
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
///     timeline.add_clip(video, clip)?;
/// }
/// let track = timeline.track(video).ok_or(Error::UnknownTrack { track: video })?;
/// assert_eq!((track.kind(), track.name.as_str()), (TrackKind::Video, "V1"));
/// // Le clip sous un instant, en O(log n) ; la borne de fin est exclue.
/// assert!(track.clip_at(Timecode::new(3, 1)?).is_some());
/// assert!(track.clip_at(Timecode::new(4, 1)?).is_none());
/// // Les clips d'un intervalle : ceux qui partagent un instant avec lui.
/// let middle = TimeRange::new(Timecode::new(1, 1)?, Timecode::new(2, 1)?)?;
/// assert_eq!(track.clips_in(middle).count(), 2);
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(
    try_from = "crate::track::serialize::Stored",
    into = "crate::track::serialize::Stored"
)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[expect(
    clippy::struct_excessive_bools,
    reason = "muette, verrouillée, en solo, synthétique, guide : cinq réglages indépendants"
)]
pub struct Track {
    id: TrackId,
    kind: TrackKind,
    /// Nom affiché.
    pub name: String,
    /// Piste muette : ses clips ne sortent pas au rendu.
    pub muted: bool,
    /// Piste verrouillée : les opérations d'édition la refusent.
    pub locked: bool,
    /// Volume de la piste au mélange ; sans effet sur une piste sans son.
    pub volume: Volume,
    /// Piste en solo (SV-413) : dès qu'une piste qui sonne l'est, seules
    /// celles en solo s'entendent ([`Timeline::heard`](crate::Timeline::heard)).
    pub solo: bool,
    /// Panoramique de la piste au mélange (SV-413).
    pub pan: Pan,
    /// La piste sous laquelle celle-ci baisse, et de combien (SV-414).
    pub duck: Option<Duck>,
    /// Ce que la piste porte est généré (SV-474) : rendu 3D, image ou voix
    /// de synthèse. Le contrôle `ai_label` le lit ; le rendu l'ignore.
    pub synthetic: bool,
    /// Piste guide (SV-485) : son son s'entend en lecture et n'entre dans
    /// aucun rendu ([`Timeline::exported`](crate::Timeline::exported)).
    pub guide: bool,
    // Clé : la `position` du clip. Les intervalles des clips sont disjoints et
    // tiennent dans `Timecode` : `add_clip` le vérifie avant d'écrire.
    clips: BTreeMap<Timecode, Clip>,
    // Clé : l'instant de la coupe, fin du clip sortant et début du clip
    // entrant. Une coupe porte au plus une transition, et la carte ne contient
    // que des coupes : `set_transition` le vérifie, `remove_clip_at` le garde.
    transitions: BTreeMap<Timecode, Transition>,
    // Clé : `range.start` du calque. Vide sauf sur une piste `Text` ; les
    // intervalles sont disjoints : `add_layer` et `replace_layer` le
    // vérifient avant d'écrire.
    layers: BTreeMap<Timecode, TextLayer>,
}

impl Track {
    /// Piste vide, ni muette, ni verrouillée, ni en solo, à son plein
    /// volume et au centre.
    #[must_use]
    pub fn new(id: TrackId, kind: TrackKind, name: impl Into<String>) -> Self {
        Self {
            id,
            kind,
            name: name.into(),
            muted: false,
            locked: false,
            volume: Volume::UNITY,
            solo: false,
            pan: Pan::CENTER,
            duck: None,
            synthetic: false,
            guide: false,
            clips: BTreeMap::new(),
            transitions: BTreeMap::new(),
            layers: BTreeMap::new(),
        }
    }

    /// Identifiant de la piste.
    #[must_use]
    pub const fn id(&self) -> TrackId {
        self.id
    }

    /// Nature de la piste.
    #[must_use]
    pub const fn kind(&self) -> TrackKind {
        self.kind
    }

    /// Clips par instant de début, dans l'ordre où la piste les porte.
    ///
    /// En lecture seule : un clip ne se pose et ne se retire que par la
    /// timeline, qui tient l'index par identifiant. C'est l'ordre du
    /// domaine, celui que doit suivre un lecteur qui parcourt la piste
    /// entière ; lire un instant ou un intervalle a ses méthodes
    /// ([`Track::clip_at`], [`Track::clips_in`]).
    #[must_use]
    pub const fn clips(&self) -> &BTreeMap<Timecode, Clip> {
        &self.clips
    }

    /// Transitions par instant de coupe, dans l'ordre où la piste les porte.
    ///
    /// En lecture seule, comme les clips. Une transition n'a pas
    /// d'identifiant — sa coupe la nomme —, et c'est par cette carte qu'un
    /// lecteur les énumère toutes, y compris celle qu'un fichier relu sans
    /// ses règles a posée ailleurs que sur une coupe
    /// ([`Timeline::validate`](crate::Timeline::validate)) : aucune coupe ne
    /// la désignerait à [`Track::transition_at`].
    #[must_use]
    pub const fn transitions(&self) -> &BTreeMap<Timecode, Transition> {
        &self.transitions
    }

    /// Fin du dernier clip ou calque ; `None` sur une piste vide.
    ///
    /// Les clips sont disjoints et triés par début : le dernier à commencer
    /// est le dernier à finir. De même pour les calques.
    pub(crate) fn end(&self) -> Option<Timecode> {
        let clips = self
            .clips
            .values()
            .next_back()
            .map(|clip| stored_range(clip).end());
        let layers = self
            .layers
            .values()
            .next_back()
            .map(|layer| layer.range.end());
        max(clips, layers)
    }
}

/// Intervalle d'un clip déjà posé sur une piste.
pub(crate) fn stored_range(clip: &Clip) -> TimeRange {
    let Ok(range) = clip.timeline_range() else {
        // Chaque écrivain de `clips` a calculé cet intervalle avant de poser
        // et refusé le clip qui n'en avait pas : `add_clip` et
        // `Track::unvalidated` par `timeline_range()?` sur le clip tel quel ;
        // `apply_shift` par `shifted`, qui le recalcule sur le clip déplacé ;
        // `Track::repaired` en reposant des clips déjà posés, inchangés, ou
        // la moitié droite d'un `Clip::split_at`, qui occupe `[at, fin)` de
        // l'intervalle du clip scindé — sa source ramenée à la vitesse
        // redonne cette durée, l'arithmétique étant exacte et réduite
        // (`Timecode::fit`), et sa fin est celle du clip scindé, qui tenait.
        // `remove_clip_at` et `split_off` ne font que retirer, et rien ne
        // modifie un clip posé.
        unreachable!("l'intervalle d'un clip posé a été vérifié à la pose")
    };
    range
}

// Les aides sont `pub(super)` : les sous-modules d'écriture testent la même
// piste avec les mêmes clips. `layer_at` et `layer_on` sont `pub(crate)` :
// la timeline et sa propriété globale posent le même calque.
#[cfg(test)]
pub(crate) mod tests;
