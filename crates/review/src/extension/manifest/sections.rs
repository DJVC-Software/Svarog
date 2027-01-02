//! Les sections d'un manifeste que `provides` promet, et les listes
//! d'effets et de transitions, jugées entières : chaque élément l'est déjà
//! à la lecture (`svarog_render::EffectDef`, `svarog_render::TransitionDef`).

use svarog_render::{EffectDef, TransitionDef};

use super::ManifestError;

/// Le plus d'effets qu'une extension apporte.
const EFFECTS_MAX: usize = 32;
/// Le plus de transitions qu'une extension apporte : les formes d'`xfade`
/// admises tiennent dans un seul paquet.
const TRANSITIONS_MAX: usize = 64;

/// Vrai si `ids` compte de 1 à `max` identifiants, tous distincts.
fn distinct(mut ids: Vec<&str>, max: usize) -> bool {
    let count = ids.len();
    ids.sort_unstable();
    ids.dedup();
    count > 0 && count <= max && ids.len() == count
}

/// Les effets, s'ils sont de 1 à 32 aux identifiants distincts.
pub(super) fn judge_effects(effects: Vec<EffectDef>) -> Result<Vec<EffectDef>, ManifestError> {
    let ids = effects.iter().map(|effect| effect.id.as_str()).collect();
    if !distinct(ids, EFFECTS_MAX) {
        return Err(ManifestError::Effects);
    }
    Ok(effects)
}

/// Les transitions, si elles sont de 1 à 64 aux identifiants distincts.
pub(super) fn judge_transitions(
    transitions: Vec<TransitionDef>,
) -> Result<Vec<TransitionDef>, ManifestError> {
    let ids = transitions
        .iter()
        .map(|passage| passage.id.as_str())
        .collect();
    if !distinct(ids, TRANSITIONS_MAX) {
        return Err(ManifestError::Transitions);
    }
    Ok(transitions)
}

/// La section d'un `provides` : jugée si `provides` la promet, refusée
/// si elle manque alors, ou si elle est là sans lui.
pub(super) fn section<W, T>(
    wanted: bool,
    written: Option<W>,
    judge: fn(W) -> Result<T, ManifestError>,
) -> Result<Option<T>, ManifestError> {
    match (wanted, written) {
        (true, Some(written)) => judge(written).map(Some),
        (false, None) => Ok(None),
        (true, None) | (false, Some(_)) => Err(ManifestError::Provides),
    }
}
