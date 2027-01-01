//! Les paramètres de `timeline_edit` : vingt-trois opérations, une par
//! appel, que le champ `op` discrimine (ADR 0007).
//!
//! Un outil et non vingt-trois : ce sont autant de formes d'une même phrase —
//! changer la timeline —, et le catalogue est borné à trente outils. `op`
//! est une énumération en chaîne `snake_case`, et le schéma publie chaque
//! forme avec ses seuls champs : `additionalProperties: false` par forme,
//! `op` en constante, mesuré sur le schéma généré.
//!
//! **Les deux du fondu y sont entrées plutôt que dans un outil à elles**
//! (SV-264). `EditKind::SetTransition` et `RemoveTransition` rendent déjà
//! `"set_transition"` et `"remove_transition"` à `timeline_undo`
//! (`history/kind.rs`), dont l'invariant écrit est que l'agent relit dans
//! `undone` le mot même qu'il a écrit dans `op` : un outil séparé à
//! `op: "set"` l'aurait rompu, et le même à `op: "set_transition"` aurait
//! porté un nom redondant avec le sien. `set_transition { track_id, at }`
//! porte de plus les deux champs exacts de `split`, l'opération qui
//! fabrique la coupe qu'il nomme.
//!
//! **Les six de SV-272 y sont entrées pour la même raison**, et parce que
//! le catalogue de l'ADR 0007 n'a plus une place : régler une piste
//! (`set_track`) ou la lecture d'un clip (`set_clip`), lier et délier
//! (`link`, `unlink`), poser et retirer un marqueur (`set_marker`,
//! `remove_marker`). Les deux réglages ne prennent qu'un champ par appel
//! (`setting.rs`).
//!
//! **Les trois gestes de SV-274 aussi** : couper toutes les pistes à un
//! instant (`split_all`), retirer une sélection de clips en refermant ou en
//! laissant leurs trous (`ripple_delete_clips`, `lift_clips`). Chacun est
//! plusieurs opérations en un pas d'historique (`gesture.rs`).
//!
//! **Le lot de SV-403 enfin** (`batch`) : des opérations quelconques de
//! cette énumération, jouées en un pas, tout ou rien (`batch.rs`). Il
//! n'est pas une [`Op`] mais une [`Edit`] : son refus nomme un rang, que
//! l'application d'une opération seule n'a pas.
//!
//! Ce que le schéma ne sait pas dire est jugé ici : la forme d'un
//! identifiant (`invalid_id`, `tools/ids.rs`), celle d'un temps
//! (`invalid_time`, `tools/time.rs`), et ce que le domaine refuse d'un
//! intervalle. Ce qui passe ces juges est un [`Op`] : des valeurs du
//! domaine, et plus une seule chaîne à relire.

use crate::error::ToolError;
use rmcp::schemars;
use serde::Deserialize;

use self::fade::{RemoveTransitionParams, SetTransitionParams};
use self::gesture::{ClipsParams, SplitAllParams};
use self::link::{LinkParams, UnlinkParams};
use self::marker::{RemoveMarkerParams, SetMarkerParams};
pub(super) use self::nest::{NestParams, UnnestParams};
use self::place::{InsertParams, OverwriteParams, SplitParams};
use self::scrap::{
    AddTrackParams, ExtractParams, LiftParams, RemoveTrackParams, RippleDeleteParams,
};
use self::setting::SetClipParams;
use self::sfx::AddSfxParams as SfxParams;
use self::shift::{MoveParams, ShiftParams, TrimParams};
use self::track::SetTrackParams;

pub(super) use self::batch::BatchParams;
pub(super) use self::batch::{Edit, Ranked};
pub(in crate::tools) use self::batch::{MAX_OPS, failed, nested, too_large};
pub(in crate::tools) use self::fade::TransitionKindParams;
pub(super) use self::follow::{Follow, PunchIn};
pub(super) use self::gesture::Gesture;
pub(super) use self::marker::PendingMarker;
pub(super) use self::op::{Cut, Op, Pending, Span};
pub(in crate::tools) use self::scrap::TrackKindParams;
pub(super) use self::seen::{Seen, Times};
pub(super) use self::setting::ClipSetting;
pub(super) use self::sfx::{AddSfxParams, TRACK as SFX_TRACK, trackless};
pub(super) use self::steady::SteadyPatch;
pub(super) use self::track::TrackSetting;
pub(super) use self::transform::TransformPatch;

mod added;
mod batch;
mod color;
mod cutout;
mod duck;
mod effects;
mod fade;
mod follow;
mod gesture;
mod imports;
mod instants;
mod keyed;
mod link;
mod marker;
mod motion;
mod nest;
mod op;
mod picture;
mod place;
mod ramp;
mod scalar;
mod scrap;
mod seen;
mod setting;
mod sfx;
mod shift;
mod single;
mod sound;
mod source;
mod steady;
mod track;
mod transform;

/// Paramètres de `timeline_edit`.
// `schemars` écrit un `oneOf` d'objets sans `type` à la racine ; la
// spécification MCP veut que tout `inputSchema` porte `"type": "object"`,
// et `described_tool` refuse le schéma sans lui. Les vingt-trois formes
// sont des objets : le déclarer à la racine ne contredit aucune d'elles.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(extend("type" = "object"))]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum EditParams {
    /// Pose un clip et recule ce qui suit.
    Insert(InsertParams),
    /// Pose un clip par-dessus ce qui occupe la place, sans rien décaler.
    Overwrite(OverwriteParams),
    /// Coupe en deux le clip qu'un instant traverse.
    Split(SplitParams),
    /// Déplace une borne d'un clip.
    Trim(TrimParams),
    /// Déplace un clip, sur sa piste ou sur une autre.
    #[serde(rename = "move")]
    Move(MoveParams),
    /// Fait glisser la part de média que joue un clip, sans le déplacer.
    Slip(ShiftParams),
    /// Déplace un clip et rogne ses voisins d'autant.
    Slide(ShiftParams),
    /// Retire un clip et avance ce qui le suivait.
    RippleDelete(RippleDeleteParams),
    /// Vide un intervalle d'une piste en laissant le trou.
    Lift(LiftParams),
    /// Vide un intervalle de toutes les pistes et referme le trou.
    Extract(ExtractParams),
    /// Ajoute une piste à la fin de la pile.
    AddTrack(AddTrackParams),
    /// Retire une piste et tout ce qu'elle porte.
    RemoveTrack(RemoveTrackParams),
    /// Pose un fondu sur une coupe, ou remplace celui qui s'y trouve. Le
    /// mélange est à cheval sur la coupe, moitié de sa durée de chaque
    /// côté. Le rendu l'élargit à la plus petite fenêtre de trames qui le
    /// contient : chacun des deux clips doit porter, au-delà de sa borne,
    /// le matériau de source que consomme la moitié de l'emprise
    /// **arrondie à la trame supérieure** — jusqu'à une trame de la
    /// cadence de sortie de plus que la moitié de la durée demandée —, à
    /// la vitesse de ce clip. Rien ne le vérifie ici, et un clip qui n'en
    /// a pas ne fait pas refuser cet appel : il fait échouer le rendu en
    /// `transition_without_handle`, qui nomme le côté et ce qui lui
    /// manque. Une durée plus courte qu'une trame de la cadence de sortie
    /// le fait échouer de même, en `transition_shorter_than_a_frame`. Les
    /// deux se lisent dans `render_status`, et non dans la réponse de
    /// `render_start`.
    SetTransition(SetTransitionParams),
    /// Retire le fondu posé sur une coupe. Une coupe qui n'en porte pas
    /// n'écrit rien : la réponse aboutit et `history_position` ne bouge
    /// pas.
    RemoveTransition(RemoveTransitionParams),
    /// Règle une piste : son nom, muette ou non, verrouillée ou non, son
    /// volume, en solo ou non, son panoramique, son ducking, synthétique
    /// ou non (`synthetic`, pour le contrôle `ai_label`), guide ou non
    /// (`guide`, une piste audio entendue en lecture et jamais rendue,
    /// SV-485) — un ou plusieurs de ces champs, écrits en un seul pas, tout ou rien
    /// (SV-474), et `empty_update` sans aucun. Verrouillée, elle refuse le montage de
    /// ses clips (`track_locked`), hors `link` et `unlink`, qui n'écrivent
    /// que les groupes ; ce même appel la déverrouille. Le réglage déjà en
    /// place n'écrit rien : `history_position` ne bouge pas.
    SetTrack(SetTrackParams),
    /// Règle un clip : actif ou non, sa vitesse, son volume, son fondu
    /// d'entrée ou de sortie, son panoramique, la transformation ou la
    /// couleur de son image, ses mouvements de caméra (`motion` : punchs,
    /// tremblements, pulsation, `pulse.at: "bars"` sur les temps forts
    /// d'un clip de musique), son sens (`reverse`) ou sa rampe de vitesse
    /// (`ramp`) — un seul de ces champs par appel, `exclusive_params` sinon, et
    /// `empty_update` sans aucun. `transform`, `color` et `motion` sont des objets :
    /// leurs membres absents gardent leur valeur, et l'appel entier est un
    /// pas. La vitesse
    /// garde la position et la source ; la fin suit, et le fondu de la
    /// coupe qu'elle quitte part avec elle ; elle est refusée en
    /// `fades_too_long` si les fondus du clip n'y tiennent plus. Une
    /// découpe laisse le fondu d'entrée à la première moitié et celui de
    /// sortie à la seconde ; un rognage raccourcit celui du côté rogné.
    /// Seul le clip nommé change, pas les membres de son groupe de liens.
    SetClip(Box<SetClipParams>),
    /// Lie des clips de pistes différentes : `split`, `move`, `trim` et
    /// `slip` s'appliquent alors à chaque membre, au même instant ou du
    /// même écart, et un refus sur l'un n'écrit sur aucun ; `slide` ne se
    /// propage pas. Le groupe se lit dans `link_group_id`
    /// (`timeline_inspect`).
    Link(LinkParams),
    /// Retire un clip de son groupe de liens ; un groupe réduit à un seul
    /// membre se dissout.
    Unlink(UnlinkParams),
    /// Pose un marqueur neuf, toutes pistes confondues, et rend son
    /// identifiant dans `created_marker_ids`. Ne remplace rien : changer un
    /// marqueur, c'est le retirer puis en poser un autre.
    SetMarker(SetMarkerParams),
    /// Retire un marqueur. Un identifiant qu'aucun marqueur ne porte
    /// n'écrit rien : la réponse aboutit et `history_position` ne bouge
    /// pas.
    RemoveMarker(RemoveMarkerParams),
    /// Coupe à un même instant chaque piste nommée, ou toutes les non
    /// verrouillées, là où un clip le traverse ; une piste où rien ne le
    /// traverse n'est pas coupée, et une verrouillée nommée est refusée
    /// (`track_locked`). Un clip lié se coupe avec ses membres, comme par
    /// `split`. Rend dans `created_clip_ids` les deux moitiés de chaque
    /// clip coupé, hors celles des membres coupés avec lui. Un seul pas
    /// d'historique : un `timeline_undo` défait toutes les coupes, et un
    /// refus sur l'une n'en écrit aucune.
    SplitAll(SplitAllParams),
    /// Retire des clips et avance, sur la piste de chacun, ce qui le
    /// suivait. Un seul pas d'historique, et un refus sur l'un n'en retire
    /// aucun.
    RippleDeleteClips(ClipsParams),
    /// Retire des clips en laissant leurs trous. Un seul pas d'historique,
    /// et un refus sur l'un n'en retire aucun.
    LiftClips(ClipsParams),
    /// Pose un bruitage de la bibliothèque par son nom (`whoosh`, `boom`,
    /// `thud`, `sizzle`, `boing`, `rumble`, `pop`, `riser`, `impact`,
    /// `click`, ou un fichier déposé par l'utilisateur) sur la piste
    /// « Bruitages », créée si elle manque, comme un `overwrite` : ce
    /// qu'il recouvre est rogné ou retiré. La variante se donne par son
    /// rang (`variant`, à partir de 1) ou se tire de `name` et de `at`,
    /// toujours la même pour le même appel. `snap` aimante `at` sur la
    /// musique. Le fichier est copié sous `bruitages/`, à côté du projet.
    /// Dans un lot, la piste « Bruitages » doit exister avant lui.
    /// `unknown_sfx` d'un nom inconnu, avec ceux qui existent.
    AddSfx(SfxParams),
    /// Fait des clips un seul bloc, un clip comme un autre (SV-525), sur la
    /// plus basse piste vidéo choisie, au premier clip ; son contenu, un
    /// média pré-rendu en arrière-plan (`nest_pending` à l'export). Rend
    /// le bloc ; un pas ; jamais dans un lot (`nest_in_batch`).
    Nest(NestParams),
    /// Rend à leurs pistes les clips qu'un bloc montre, coupés à ses bornes,
    /// sous des identifiants neufs ; ses propres réglages sont perdus, un
    /// bloc retimé refusé (`nest_retimed`). Un pas.
    Unnest(UnnestParams),
    /// Joue `ops` dans l'ordre, tout ou rien, en un seul pas d'historique
    /// (`batch` dans `undone`).
    Batch(BatchParams),
}

impl EditParams {
    /// L'opération, ses chaînes lues et jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` si un identifiant n'est pas la forme décimale d'un
    /// entier ; `invalid_time` si un temps n'est écrit dans aucune des deux
    /// formes admises, ou ceux de `seen` ailleurs qu'en `"num/den"` ; ce
    /// que le domaine refuse d'un intervalle (`empty_range`, `overflow`) ;
    /// `invalid_speed`, `empty_update` et `exclusive_params` d'un réglage ;
    /// `nested_batch` d'un lot, qui n'est pas une opération seule.
    pub(super) fn op(self) -> Result<Op, ToolError> {
        match self {
            Self::Insert(params) => params.op(),
            Self::Overwrite(params) => params.op(),
            Self::Split(params) => params.op(),
            Self::Trim(params) => params.op(),
            Self::Move(params) => params.op(),
            Self::Slip(params) => params.slip(),
            Self::Slide(params) => params.slide(),
            Self::RippleDelete(params) => params.op(),
            Self::Lift(params) => params.op(),
            Self::Extract(params) => params.op(),
            Self::AddTrack(params) => Ok(params.op()),
            Self::RemoveTrack(params) => params.op(),
            Self::SetTransition(params) => params.op(),
            Self::RemoveTransition(params) => params.op(),
            Self::SetTrack(params) => params.op(),
            Self::SetClip(params) => params.op(),
            Self::Link(params) => params.op(),
            Self::Unlink(params) => params.op(),
            Self::SetMarker(params) => params.op(),
            Self::RemoveMarker(params) => params.op(),
            Self::SplitAll(params) => params.op(),
            Self::RippleDeleteClips(params) => params.ripple_delete(),
            Self::LiftClips(params) => params.lift(),
            Self::AddSfx(_) => Err(sfx::unresolved()),
            Self::Nest(_) | Self::Unnest(_) => Err(nest::in_batch()),
            Self::Batch(_) => Err(batch::nested()),
        }
    }

    /// L'opération seule, ou le lot, ses chaînes lues et jugées.
    ///
    /// # Errors
    ///
    /// Ceux d'[`EditParams::op`] ; ceux de [`BatchParams::ranked`] d'un lot.
    pub(super) fn edit(self) -> Result<Edit, ToolError> {
        match self {
            Self::Batch(params) => params.ranked().map(Edit::Batch),
            single => single.op().map(Edit::One),
        }
    }
}
