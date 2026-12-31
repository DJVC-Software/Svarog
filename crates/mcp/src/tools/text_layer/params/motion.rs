//! L'entrée et la sortie animées à la frontière (SV-427) : un geste en
//! `snake_case` (ADR 0007), traduit vers le domaine par un `match` sans
//! joker, et sa durée dans les trois formes d'instant.
//!
//! La durée se lit ici, ses bornes se jugent au domaine
//! ([`Animation::new`](svarog_timeline::Animation::new)), qui refuse en
//! `motion_duration` : la règle n'a qu'un lieu.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Animation, AnimationKind, FrameRate, Timecode};

use crate::error::ToolError;
use crate::tools::time;

/// Un geste et sa durée, lus ; `None` sans geste.
pub(in crate::tools::text_layer) type Cue = Option<(AnimationKind, Option<Timecode>)>;

/// Une entrée ou une sortie animée.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct AnimationParams {
    /// Le geste ; `none` retire celui en place.
    kind: AnimationKindParams,
    /// Sa durée, de 1/10 à 2 s, refusée en `motion_duration` au-delà :
    /// `"num/den"`, `"HH:MM:SS.mmm"` ou secondes décimales en chaîne
    /// (`"0.5"`). 0,5 s par défaut, 0,12 s pour `pop`.
    #[serde(default)]
    duration: Option<String>,
}

/// Les gestes prêts.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::text_layer) enum AnimationKindParams {
    /// Aucun geste.
    None,
    /// L'opacité de 0 à 1.
    Fade,
    /// Monte en place depuis le bas, en fondu ; à la sortie, part vers le
    /// haut.
    SlideUp,
    /// Descend en place depuis le haut, en fondu.
    SlideDown,
    /// Va vers la gauche, depuis la droite, en fondu.
    SlideLeft,
    /// Va vers la droite, depuis la gauche, en fondu.
    SlideRight,
    /// Grandit de la moitié de son corps au corps entier, en fondu.
    Zoom,
    /// Paraît plus grand d'un quart, puis revient à son corps.
    Pop,
    /// Tombe d'en haut et rebondit en place.
    Bounce,
    /// Les caractères paraissent un à un.
    Typewriter,
}

impl AnimationParams {
    /// Le geste lu, sa durée s'il en nomme une ; `None` pour `none`.
    ///
    /// # Errors
    ///
    /// `invalid_time` sur une durée illisible, nommée `parameter`.
    pub(in crate::tools::text_layer) fn cue(
        self,
        parameter: &'static str,
    ) -> Result<Cue, ToolError> {
        let Some(kind) = self.kind.kind() else {
            return Ok(None);
        };
        let duration = self
            .duration
            .map(|text| time::read(&text, parameter))
            .transpose()?;
        Ok(Some((kind, duration)))
    }
}

impl AnimationKindParams {
    /// Le geste du domaine ; `None` pour `none`.
    const fn kind(self) -> Option<AnimationKind> {
        Some(match self {
            Self::None => return None,
            Self::Fade => AnimationKind::Fade,
            Self::SlideUp => AnimationKind::SlideUp,
            Self::SlideDown => AnimationKind::SlideDown,
            Self::SlideLeft => AnimationKind::SlideLeft,
            Self::SlideRight => AnimationKind::SlideRight,
            Self::Zoom => AnimationKind::Zoom,
            Self::Pop => AnimationKind::Pop,
            Self::Bounce => AnimationKind::Bounce,
            Self::Typewriter => AnimationKind::Typewriter,
        })
    }
}

/// Le geste du domaine, sa durée jugée ; `None` sans geste. Sans durée
/// nommée, celle d'usage arrondie à l'image près à `rate`, la cadence du
/// projet (SV-478).
///
/// # Errors
///
/// [`TextError::MotionDuration`](svarog_timeline::TextError::MotionDuration)
/// hors de 1/10 à 2 s.
pub(in crate::tools::text_layer) fn animation(
    cue: Cue,
    rate: FrameRate,
) -> Result<Option<Animation>, svarog_timeline::Error> {
    cue.map(|(kind, duration)| {
        Animation::new(
            kind,
            duration.unwrap_or_else(|| Animation::usual_at(kind, rate)),
        )
    })
    .transpose()
}
