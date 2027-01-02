//! Domaine timeline : temps rationnel, pistes, clips, calques, opérations,
//! invariants.
//!
//! Le crate est consommé par tous les autres — rendu, projet, MCP, CLI — et
//! ne connaît ni ffmpeg, ni fichier, ni tokio : `std`, `serde` (derive) et
//! `thiserror`, rien d'autre (`docs/INGENIERIE.md` § 2.2). Ce que le
//! rendu produit et ce que le projet écrit se lit ici ; ce qui y entre est
//! jugé ici.
//!
//! # Modèle mental
//!
//! **Le temps est rationnel** (ADR 0003). Un instant ou une durée est un
//! [`Timecode`], `num / den` secondes en fraction exacte, égal, ordonné et
//! haché par valeur : `1/2` et `2/4` sont le même instant. Une cadence,
//! [`FrameRate`], et une vitesse ou une proportion, [`Ratio`], sont des
//! rationnels de même. L'arithmétique est faite de méthodes qui rendent
//! `Result` — [`Timecode::checked_add`], [`Timecode::checked_sub`], … —
//! parce qu'aucun débordement n'est silencieux, et un changement de base
//! qui ne tombe pas juste est un refus ([`Timecode::rescale`]) sauf sous le
//! nom qui dit l'arrondi ([`Timecode::rescale_round`]). Un décimal écrit
//! `chiffres[.chiffres]` se lit en rationnel exact ([`Timecode::from_decimal`],
//! [`Ratio::from_decimal`]). Un `f64` n'apparaît qu'à l'affichage. Un
//! intervalle, [`TimeRange`], est semi-ouvert, `[start, end)`, et jamais
//! vide : deux intervalles adjacents ne partagent aucun instant.
//!
//! **Les médias sont des références.** La timeline ne garde ni chemin ni
//! codec : un [`MediaRef`] dit ce qui borne un clip — la durée — et sur
//! quelle nature de piste il se joue ; l'adaptateur `media` le construit
//! en sondant le fichier. Une opération qui borne la source d'un clip
//! reçoit son média de l'appelant, seul ou dans un [`MediaCatalog`]
//! ([`MediaLookup`]).
//!
//! **La [`Timeline`] assemble tout.** Des [`TimelineSettings`] fixés à la
//! construction, des pistes dans l'ordre d'empilement, des [`Markers`] et
//! des [`Regions`] qui annotent des instants de la timeline et ne bougent
//! jamais avec les clips, des groupes de clips liés, et l'[`IdGen`] qui
//! nomme chaque entité : un seul compteur pour les sept familles
//! d'identifiants ([`ClipId`], [`TrackId`], …), deux timelines construites
//! de la même façon portent les mêmes.
//!
//! **Une [`Track`] est typée** ([`TrackKind`]) : on n'y pose que ce qui lui
//! correspond. Elle indexe ses clips par instant de début et n'en laisse
//! jamais deux se chevaucher, le clip sous un instant se trouvant en
//! O(log n) ([`Track::clip_at`]). Verrouillée, elle refuse le montage.
//!
//! **Un [`Clip`] lie deux intervalles** : `source`, dans le média, et celui
//! qu'il occupe sur la piste, dérivé de `position`, de la durée de la
//! source et de la vitesse ([`Clip::timeline_range`]) — jamais gardé, pour
//! que deux champs ne se contredisent pas. Les clips ne s'écrivent que par
//! la timeline, qui tient l'index par identifiant : [`Timeline::add_clip`],
//! [`Timeline::remove_clip`], et les opérations qui s'en composent —
//! [`Timeline::insert`] (ce qui suit recule), [`Timeline::overwrite`] (rien
//! ne bouge), [`Timeline::split`], [`Timeline::trim`],
//! [`Timeline::ripple_delete`], [`Timeline::lift`], [`Timeline::extract`],
//! [`Timeline::move_clip`], [`Timeline::slip`], [`Timeline::slide`]. Chaque
//! opération juge tout avant d'écrire : rien n'est écrit sur refus. La
//! timeline se lit par instant ([`Timeline::clips_at`]), par trou
//! ([`Timeline::gaps`]) ou par [`Segment`] ([`Timeline::segments`]) : les
//! intervalles sur lesquels l'ensemble des clips actifs ne change pas,
//! ce que le rendu compile un par un.
//!
//! **Une [`Transition`] se pose sur une coupe**, l'instant où un clip finit
//! et où le suivant commence ([`Track::set_transition`]) ; elle ne dure pas
//! plus que le plus court des deux et part avec l'un d'eux.
//!
//! **Un [`TextLayer`] est du texte et un style** ([`TextStyle`]), jamais
//! des pixels : la localisation remplace le texte et garde le reste. Une
//! piste `Text` le porte ([`Timeline::add_layer`]), sur le modèle des clips.
//!
//! **Des clips liés** ([`Timeline::link`], [`LinkGroup`]) — l'image et le
//! son d'une même prise — se scindent, se déplacent, se rognent et
//! glissent ensemble, ou pas du tout : le refus d'un membre est celui de
//! l'opération.
//!
//! **L'[`Editor`]** assemble une timeline et l'historique de ce qu'on lui a
//! fait : chaque opération y a sa méthode, [`Editor::undo`] et
//! [`Editor::redo`] les défont et les refont, la timeline elle-même n'en
//! garde aucune trace.
//!
//! # Invariants
//!
//! Ce que chaque écriture garde pas à pas et que
//! [`Timeline::check_invariants`] prouve sur l'état entier :
//!
//! - deux clips d'une piste ne partagent aucun instant ; deux calques d'une
//!   piste non plus, et seule une piste `Text` porte des calques ;
//! - chaque transition est posée sur une coupe, avec une durée strictement
//!   positive qui tient dans ses deux clips ;
//! - aucun identifiant de piste, de clip, de marqueur ni de région n'est
//!   porté deux fois, et l'index par identifiant place chaque clip là où sa
//!   piste le porte ;
//! - chaque groupe de liens a au moins deux membres, tous posés, chacun sur
//!   une piste différente ;
//! - la source d'un clip est dans `[0, durée du média)`, ce que
//!   [`Clip::new`] tient à la construction et que le rognage et le
//!   glissement tiennent ensuite ;
//! - aucune séquence d'opérations ne les rompt : tenu sous `proptest`
//!   (`docs/INGENIERIE.md` § 3.5).
//!
//! # Sérialisation
//!
//! Tout le domaine se sérialise par `serde` — le temps en `"num/den"`, les
//! couleurs en `"#rrggbbaa"`, les index jamais — et se relit par les mêmes
//! règles que les opérations : un fichier n'a pas plus de droits qu'une
//! écriture. Le format de fichier appartient à `project`. Un fichier qui
//! viole une règle se relit aussi sans elles ([`Unvalidated`]) pour que
//! [`Timeline::validate`] nomme chaque [`Violation`] au lieu de refuser la
//! première, et que [`Timeline::repair`] rogne au plus court ce qui ne
//! tient pas ([`Repair`]).
//!
//! # Erreurs
//!
//! Chaque refus est une variante d'[`Error`] nommée par la règle violée ;
//! une règle d'une sous-famille ([`LinkError`], [`ParseError`],
//! [`HistoryError`]) arrive enveloppée, son message tel quel.
//!
//! ```
//! use svarog_timeline::{Error, ParseError, TimeRange, Timecode};
//!
//! # fn main() -> Result<(), Error> {
//! let zero = Timecode::new(0, 1)?;
//! let refused = TimeRange::new(zero, zero);
//! assert_eq!(refused, Err(Error::EmptyRange { duration: zero }));
//! assert_eq!(
//!     refused.map_err(|error| error.to_string()),
//!     Err("intervalle vide : durée 0/1 s".to_owned())
//! );
//! let not_a_decimal = Timecode::from_decimal("N/A");
//! assert!(matches!(not_a_decimal, Err(Error::Parse(ParseError::InvalidDecimal { .. }))));
//! # Ok(())
//! # }
//! ```
//!
// L'exemple de bout en bout vit à part, dans la documentation du crate
// qu'il complète : `cargo test --doc` en exécute le code comme ci-dessus.
#![doc = include_str!("exemple.md")]

mod anchor;
mod animated;
mod arithmetic;
mod catalog;
mod chapters;
mod clip;
mod color;
mod decimal;
mod display;
mod duck;
mod editor;
mod error;
#[cfg(any(test, feature = "fixtures"))]
pub mod fixtures;
mod frame_rate;
mod frames;
mod guide;
mod ids;
mod level;
mod lookup;
mod marker;
mod master;
mod media_ref;
mod mix_check;
mod moments;
mod nest;
mod opening;
mod overlap;
mod pan;
mod publish_check;
mod range;
mod ratio;
mod region;
mod repair;
mod rescale;
// Les deux champs dont le schéma publié (SV-118) s'écrit à la main, et la
// mesure qui l'exige. Sans la feature, rien de tout cela n'existe.
#[cfg(feature = "schema")]
mod schema;
mod serialize;
mod slip;
mod split;
mod text_layer;
mod text_motion;
mod text_style;
mod timecode;
mod timeline;
mod track;
mod transition;
mod trim;
mod violation;
mod volume;

pub use anchor::{Anchor, Placement};
pub use animated::{Animated, Ease, Keyframe, Keys, KeysError};
pub use catalog::{MediaCatalog, MediaLookup};
pub use chapters::{Chapter, ChapterWarning, Chapters, youtube_chapters};
pub use clip::{
    Amount, Band, Blend, Clip, ClipEffects, ClipSound, ColorGrade, Edges, EffectToken, EffectValue,
    ExtensionEffect, Key, Lut, Mask, Motion, Pose, Pulse, Punch, Rgb, Shake, Shakiness, Shape,
    Share, Smoothing, Stabilization, Strength, TokenError, Transform, VideoEffects,
};
pub use color::Rgba;
pub use display::FrameDisplay;
pub use duck::{Depth, Duck};
pub use editor::kind::EditKind;
pub use editor::{BatchRefusal, Editor, SpeedRamp};
pub use error::{
    Error, GridError, HistoryError, LayerError, LinkError, NameError, NestError, Operation,
    ParseError, TextError,
};
pub use frame_rate::FrameRate;
pub use guide::Passage;
pub use ids::{
    AnyId, ClipId, Id, IdGen, LayerId, LinkGroupId, MarkerId, MediaId, RegionId, TrackId,
};
pub use level::{Level, LevelError};
pub use marker::{Marker, MarkerColor, Markers};
pub use master::{Master, MasterError};
pub use media_ref::MediaRef;
pub use mix_check::{
    Alert, Defect, MixLevels, MixThresholds, PEAK_FRAME, Role, check_mix, level_alerts,
};
pub use moments::{Gestures, Moment, MomentKind, is_music_track};
pub use nest::Nest;
pub use opening::{Cues, Glimpse, Haystack, Opening, guess_by_cues, is_voice_track};
pub use pan::Pan;
pub use publish_check::{
    Area, Avoid, Brief, COVER_FONTS, Caption, Cover, Cue, Glyphs, Lift, Mark, Network, Published,
    Source, Spot, SubtitleBand, Tip, Topic, Verdict, advise, caption_alerts, cover_title, lift,
    subject_alerts, title_spots,
};
pub use range::TimeRange;
pub use ratio::Ratio;
pub use region::{Region, RegionKind, Regions};
pub use repair::Repair;
pub use text_layer::TextLayer;
pub use text_motion::{Animation, AnimationKind, TextMotion};
pub use text_style::{
    Align, Bottom, CaptionHeight, Entrance, Finish, GroupSize, Karaoke, LineWidth, Outline, Shadow,
    TextPreset, TextStyle, WordScale, default_box_padding,
};
pub use timecode::Timecode;
pub use timeline::{
    Insertion, LinkGroup, Move, Nesting, Segment, Timeline, TimelineSettings, Trim, TrimMode,
    Unvalidated,
};
pub use track::{Track, TrackKind};
pub use transition::{ExtensionTransition, Transition, TransitionKind};
pub use trim::Edge;
pub use violation::{Violation, ViolationKind};
pub use volume::{Volume, VolumeError};
