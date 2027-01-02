//! Les deux opérations qui posent ou retirent un fondu sur une coupe :
//! `set_transition`, `remove_transition`.
//!
//! Les deux nomment leur coupe des deux champs mêmes de `split` — une
//! piste, un instant —, parce que c'est `split` qui la fabrique : une
//! coupe se nomme ici comme elle s'obtient là.
//!
//! **Rien du signe ni de la longueur de `duration` n'est jugé ici.**
//! `"0/1"` et `"-1/2"` se lisent en [`Timecode`](svarog_timeline::Timecode)
//! et c'est [`Track::check_transition`](svarog_timeline::Track) qui les
//! refuse, `empty_range` en main ; juger ici doublerait une règle du
//! domaine, et la frontière finirait par en rendre une autre que lui.
//!
//! **La grille ne descend pas sur `D`, et SV-284 ne l'y a pas fait
//! descendre.** Ce que ce ticket a calé sur la trame est l'emprise
//! **rendue** (`render/compile/transitions/grid.rs`), non la durée
//! posée : `D` reste acceptée hors trame, relue hors trame, et c'est le
//! rendu qui l'élargit jusqu'à la trame. **Le contrat publié ne se
//! resserre donc pas à la pose — il se resserre au rendu**, et pour
//! l'agent c'est la même chose : la poignée que
//! `transition_without_handle` réclame vaut désormais `ceil(D/2)`
//! trames, jusqu'à une trame de plus que `D/2` de chaque côté. Un
//! appelant qui provisionnait exactement `D/2` — ce que la phrase
//! publiée disait — voit son rendu échouer depuis ce ticket. Les deux
//! descriptions le disent : celle de l'opération pour la poignée, celle
//! de `duration` pour la largeur du mélange.
//!
//! **Ce que le domaine juge, mesuré.** `check_transition` ne teste que
//! deux choses : `duration.num() > 0`, et `duration` au plus la durée
//! timeline du plus court des deux clips. Il ne connaît **aucune grille de
//! trames** et ne sait rien des médias. Deux états sont donc posables et
//! non rendables, et ils sont deux, non un : une durée plus courte qu'une
//! trame de la cadence de sortie (`Error::TransitionShorterThanAFrame`,
//! `render/compile/transitions.rs`), et un clip sans le matériau de source
//! que sa moitié d'emprise **calée** réclame
//! (`Error::TransitionWithoutHandle`). Le
//! même motif vaut pour les deux — c'est le rendu qui tranche — et les
//! descriptions les nomment tous les deux.
//!
//! La table des formes est la seconde écriture de celle qu'`items.rs`
//! rend à la lecture : une table d'entrée et une de sortie, comme
//! `TrackKindParams` en est le précédent. Ce qui les tient ensemble n'est
//! pas un type partagé mais un test — chaque forme posée par cet outil et
//! relue par `timeline_inspect` (`tests/fading.rs`).

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{EffectToken, ExtensionTransition, Transition, TransitionKind};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::time;
use crate::tools::tracks::{TRACK, TrackRef};

use super::{Cut, Op};

/// Paramètres de `set_transition`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SetTransitionParams {
    /// Piste où le fondu se pose, forme décimale de son identifiant. Ou
    /// bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste où le fondu se pose, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Instant de la coupe : un clip doit y finir et un autre y
    /// commencer. `"num/den"` (`"2/1"`) ou `"HH:MM:SS.mmm"`.
    at: String,
    /// Forme de la transition : `cross_fade`, `dip_to_black`,
    /// `dip_to_white`, une forme de la bibliothèque (volets,
    /// glissements, poussées, zoom, cercles, dissolution, flou, pixels,
    /// rideaux), ou celle d'une extension active,
    /// `{"extension": "transitions-plus", "transition": "vent-droite"}` ;
    /// une transition qu'aucune extension active n'apporte est refusée en
    /// `unknown_transition_shape`.
    kind: TransitionKindParams,
    /// Durée du mélange, strictement positive, dans les mêmes deux formes
    /// que l'instant ; au plus la durée timeline du plus court des deux
    /// clips de la coupe. Au moins une trame de la cadence de sortie : en
    /// deçà, la pose aboutit et c'est le rendu qui échoue, en
    /// `transition_shorter_than_a_frame` lu par `render_status`. C'est la
    /// seule durée de l'outil qui n'ait pas à tomber sur une trame : une
    /// demi-seconde à 25 i/s, soit 12,5 trames, est posée et relue telle
    /// quelle. Le rendu, lui, pose le mélange sur la plus petite fenêtre
    /// de trames qui le contient : il peut durer jusqu'à deux trames de
    /// plus que la durée demandée (SV-284).
    duration: String,
}

/// Paramètres de `remove_transition`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct RemoveTransitionParams {
    /// Piste d'où le fondu part, forme décimale de son identifiant. Ou
    /// bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste d'où le fondu part, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Instant de la coupe dont le fondu part ; une coupe qui n'en porte
    /// pas n'écrit rien et laisse le rang de l'historique où il est.
    at: String,
}

/// Forme d'une transition : un fondu, ou une forme de la bibliothèque
/// (SV-444). Le sens d'un volet, d'un glissement ou d'une poussée est le
/// bord d'où l'entrant arrive.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools) enum TransitionKindParams {
    /// Fondu enchaîné : le sortant s'efface pendant que l'entrant
    /// apparaît.
    CrossFade,
    /// Fondu au noir, puis depuis le noir.
    DipToBlack,
    /// Fondu au blanc, puis depuis le blanc.
    DipToWhite,
    /// Volet : une frontière nette découvre l'entrant depuis la gauche ;
    /// à mi-durée, la moitié gauche de l'image est l'entrant.
    WipeFromLeft,
    /// Volet depuis la droite.
    WipeFromRight,
    /// Volet depuis le haut.
    WipeFromTop,
    /// Volet depuis le bas.
    WipeFromBottom,
    /// Glissement : l'entrant entre par la gauche et recouvre le
    /// sortant, qui reste en place.
    SlideFromLeft,
    /// Glissement depuis la droite.
    SlideFromRight,
    /// Glissement depuis le haut.
    SlideFromTop,
    /// Glissement depuis le bas.
    SlideFromBottom,
    /// Poussée : l'entrant entre par la gauche et pousse le sortant
    /// hors de l'image.
    PushFromLeft,
    /// Poussée depuis la droite.
    PushFromRight,
    /// Poussée depuis le haut.
    PushFromTop,
    /// Poussée depuis le bas.
    PushFromBottom,
    /// Zoom : le sortant grossit vers le centre et se fond dans l'entrant.
    ZoomIn,
    /// Cercle qui s'ouvre depuis le centre sur l'entrant.
    CircleOpen,
    /// Cercle qui se ferme vers le centre sur le sortant.
    CircleClose,
    /// Dissolution : l'entrant gagne point par point, au hasard.
    Dissolve,
    /// Flou : le sortant se brouille dans l'entrant.
    Blur,
    /// Pixels : l'image se pixellise puis se reforme sur l'entrant.
    Pixelize,
    /// Rideau horizontal : une bande horizontale s'ouvre depuis le
    /// milieu.
    CurtainHorizontal,
    /// Rideau vertical : une bande verticale s'ouvre depuis le milieu.
    CurtainVertical,
    /// Une transition qu'une extension active apporte (SV-552).
    #[serde(untagged)]
    Extension(ExtensionShapeParams),
}

/// Une transition d'extension : son extension et son identifiant.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools) struct ExtensionShapeParams {
    /// Le nom de l'extension, celui de son manifeste : `a-z`, `0-9`, `-`.
    extension: String,
    /// L'identifiant de la transition dans ce manifeste.
    transition: String,
}

impl SetTransitionParams {
    /// La pose, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste, `invalid_time` sur l'instant ou sur la
    /// durée. Que la coupe existe et que la durée y tienne, c'est le
    /// domaine qui le dira, à l'opération.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let cut = Cut {
            track: TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?,
            at: time::read(&self.at, "at")?,
        };
        let transition = Transition {
            kind: self.kind.kind()?,
            duration: time::read(&self.duration, "duration")?,
        };
        Ok(Op::SetTransition(cut, transition))
    }
}

impl RemoveTransitionParams {
    /// Le retrait, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste, `invalid_time` sur l'instant.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::RemoveTransition(Cut {
            track: TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?,
            at: time::read(&self.at, "at")?,
        }))
    }
}

impl TransitionKindParams {
    /// La forme du domaine.
    ///
    /// # Errors
    ///
    /// `invalid_params` pour un nom d'extension ou de transition qui
    /// n'est pas un mot court.
    fn kind(self) -> Result<TransitionKind, ToolError> {
        Ok(match self {
            Self::Extension(given) => TransitionKind::Extension(given.read()?),
            Self::CrossFade => TransitionKind::CrossFade,
            Self::DipToBlack => TransitionKind::DipToBlack,
            Self::DipToWhite => TransitionKind::DipToWhite,
            Self::WipeFromLeft => TransitionKind::WipeFromLeft,
            Self::WipeFromRight => TransitionKind::WipeFromRight,
            Self::WipeFromTop => TransitionKind::WipeFromTop,
            Self::WipeFromBottom => TransitionKind::WipeFromBottom,
            Self::SlideFromLeft => TransitionKind::SlideFromLeft,
            Self::SlideFromRight => TransitionKind::SlideFromRight,
            Self::SlideFromTop => TransitionKind::SlideFromTop,
            Self::SlideFromBottom => TransitionKind::SlideFromBottom,
            Self::PushFromLeft => TransitionKind::PushFromLeft,
            Self::PushFromRight => TransitionKind::PushFromRight,
            Self::PushFromTop => TransitionKind::PushFromTop,
            Self::PushFromBottom => TransitionKind::PushFromBottom,
            Self::ZoomIn => TransitionKind::ZoomIn,
            Self::CircleOpen => TransitionKind::CircleOpen,
            Self::CircleClose => TransitionKind::CircleClose,
            Self::Dissolve => TransitionKind::Dissolve,
            Self::Blur => TransitionKind::Blur,
            Self::Pixelize => TransitionKind::Pixelize,
            Self::CurtainHorizontal => TransitionKind::CurtainHorizontal,
            Self::CurtainVertical => TransitionKind::CurtainVertical,
        })
    }
}

impl ExtensionShapeParams {
    /// La référence du domaine, ses deux mots jugés.
    fn read(self) -> Result<ExtensionTransition, ToolError> {
        let word = |text: &str| {
            EffectToken::new(text)
                .map_err(|why| tool_error(INVALID_PARAMS, format!("kind : {why}")))
        };
        Ok(ExtensionTransition {
            extension: word(&self.extension)?,
            transition: word(&self.transition)?,
        })
    }
}
