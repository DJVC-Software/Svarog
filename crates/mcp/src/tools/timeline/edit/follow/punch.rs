//! L'échelle d'un punch-in : le cadrage suivi, agrandi le temps d'une
//! réplique.
//!
//! **Dans la réplique, pas autour** : l'entrée commence à son début, la
//! sortie finit à sa fin, chacune adoucie en `3p² − 2p³` (`Ease::Ease`).
//! Une réplique plus courte que deux entrées partage sa durée entre les
//! deux ; une entrée nulle dure une trame, pour que deux images clés ne
//! tombent jamais au même instant.

use svarog_timeline::{Animated, Ease, Keyframe, Keys, Level, Timecode};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

/// La réplique dans le temps du clip, et comment y entrer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Window {
    /// Son début, depuis le début du clip.
    pub(super) start: Timecode,
    /// Sa fin, depuis le début du clip.
    pub(super) end: Timecode,
    /// La durée de l'entrée et de la sortie.
    pub(super) ease: Timecode,
    /// Une trame de la timeline : la plus courte entrée.
    pub(super) frame: Timecode,
}

/// L'échelle qui va de `base` à `peak` centièmes pendant `window`.
///
/// # Errors
///
/// `invalid_params` si la réplique dure moins de deux trames ou si une
/// échelle sort de 1 à 1000.
pub(super) fn scale(base: i32, peak: i32, window: Window) -> Result<Animated<1, 1000>, ToolError> {
    let Window {
        start,
        end,
        ease,
        frame,
    } = window;
    let span = end.checked_sub(start).map_err(ToolError::from)?;
    let doubled = frame.checked_mul(2).map_err(ToolError::from)?;
    if span < doubled {
        return Err(refused(
            "la réplique dure moins de deux trames pendant le clip",
        ));
    }
    let half =
        Timecode::new(span.num(), span.den().get().saturating_mul(2)).map_err(ToolError::from)?;
    let ramp = ease.max(frame).min(half);
    let held = start.checked_add(ramp).map_err(ToolError::from)?;
    let leave = end.checked_sub(ramp).map_err(ToolError::from)?;
    let mut keys = vec![
        key(start, base, Ease::Ease)?,
        key(held, peak, Ease::Linear)?,
    ];
    if leave > held {
        keys.push(key(leave, peak, Ease::Ease)?);
    } else if let Some(last) = keys.last_mut() {
        last.ease = Ease::Ease;
    }
    keys.push(key(end, base, Ease::Linear)?);
    let keys = Keys::new(keys).map_err(|why| refused(&why.to_string()))?;
    Ok(Animated::Keyed { keys })
}

/// Une image clé de l'échelle.
fn key(at: Timecode, value: i32, ease: Ease) -> Result<Keyframe<1, 1000>, ToolError> {
    let value = Level::new(value).map_err(|_| refused("échelle au-delà de 1000 centièmes"))?;
    Ok(Keyframe { at, value, ease })
}

/// Le refus d'un punch-in.
fn refused(why: &str) -> ToolError {
    tool_error(INVALID_PARAMS, format!("transform.follow.punch_in : {why}"))
        .with_details(serde_json::json!({ "parameter": "transform.follow.punch_in" }))
}
