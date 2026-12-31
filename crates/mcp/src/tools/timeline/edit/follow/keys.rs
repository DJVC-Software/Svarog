//! Des images clés aussi rares que le cadrage le permet.
//!
//! Le cadrage se calcule trame par trame ; une image clé par trame se
//! lirait mal dans l'inspecteur et alourdirait l'expression que ffmpeg
//! relit à chaque trame. **On garde la plus longue ligne droite** depuis
//! chaque image clé posée : tant que la valeur que le domaine lit entre
//! deux images clés (`Animated::at`, exactement) reste à `TOLERANCE`
//! pixels du cadrage voulu et dans sa portée, aucune image clé de plus.
//! La portée, celle qui ne montre aucun bord noir, est jugée à chaque
//! trame : une ligne droite ne la quitte jamais, même quand l'échelle
//! change sous elle.

use svarog_timeline::{Animated, Ease, Keyframe, Keys, Level, Timecode};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

/// L'écart au cadrage voulu qu'une ligne droite peut prendre, en pixels.
const TOLERANCE: i32 = 2;

/// Une valeur voulue à chaque trame, et sa portée, bornes comprises.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Wanted {
    /// La valeur voulue, dans la portée.
    pub(super) value: i32,
    /// La plus petite permise.
    pub(super) low: i32,
    /// La plus grande permise.
    pub(super) high: i32,
}

/// Le réglage qui suit `wanted`, une trame à chaque instant `offsets` :
/// fixe s'il ne bouge pas, en images clés linéaires sinon.
///
/// # Errors
///
/// Ceux du domaine sur un instant hors de l'étendue de [`Timecode`] ; une
/// valeur hors des bornes du réglage est ramenée à la borne.
pub(super) fn keyed<const MIN: i32, const MAX: i32>(
    wanted: &[Wanted],
    offsets: &[Timecode],
) -> Result<Animated<MIN, MAX>, ToolError> {
    let key = |rank: usize| -> Result<Keyframe<MIN, MAX>, ToolError> {
        Ok(Keyframe {
            at: offsets[rank],
            value: level(wanted[rank].value)?,
            ease: Ease::Linear,
        })
    };
    let Some(first) = wanted.first() else {
        return Ok(Animated::Fixed(level(0)?));
    };
    if wanted.iter().all(|one| one.value == first.value) {
        return Ok(Animated::Fixed(level(first.value)?));
    }
    let mut keys = vec![key(0)?];
    let mut from = 0;
    while from + 1 < wanted.len() {
        let mut to = from + 1;
        while to + 1 < wanted.len() && fits((key(from)?, key(to + 1)?), wanted, offsets, from)? {
            to += 1;
        }
        keys.push(key(to)?);
        from = to;
    }
    let keys = Keys::new(keys).map_err(|why| refused(&why.to_string()))?;
    Ok(Animated::Keyed { keys })
}

/// `value` ramenée dans les bornes du réglage.
fn level<const MIN: i32, const MAX: i32>(value: i32) -> Result<Level<MIN, MAX>, ToolError> {
    Level::new(value.clamp(MIN, MAX)).map_err(|why| refused(&why.to_string()))
}

/// Le refus d'un cadrage que le domaine n'écrit pas.
fn refused(why: &str) -> ToolError {
    tool_error(INVALID_PARAMS, format!("transform.follow : {why}"))
}

/// Vrai si la ligne droite `line`, posée à la trame `from`, tient chaque
/// trame qu'elle traverse près de ce qui est voulu et dans sa portée.
fn fits<const MIN: i32, const MAX: i32>(
    line: (Keyframe<MIN, MAX>, Keyframe<MIN, MAX>),
    wanted: &[Wanted],
    offsets: &[Timecode],
    from: usize,
) -> Result<bool, ToolError> {
    let end = line.1.at;
    let Ok(keys) = Keys::new(vec![line.0, line.1]) else {
        return Ok(false);
    };
    let segment = Animated::Keyed { keys };
    for (offset, one) in offsets.iter().zip(wanted).skip(from + 1) {
        if *offset >= end {
            break;
        }
        let value = segment.at(*offset).map_err(ToolError::from)?.value();
        if (value - one.value).abs() > TOLERANCE || value < one.low || value > one.high {
            return Ok(false);
        }
    }
    Ok(true)
}
