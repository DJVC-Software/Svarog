//! Les effets d'extension de `set_clip { extension_effects }` (SV-510),
//! jugés avant la commande contre le livre des extensions actives
//! ([`EffectBook`]) : un effet qu'aucune n'apporte, ou une valeur hors
//! de ses bornes, est refusé en `invalid_params`, le rang et le
//! paramètre nommés.
//!
//! **Un effet déjà posé, gardé à l'identique, passe sans jugement.** Un
//! projet ouvert sans l'extension d'un de ses effets garde l'effet, que
//! le rendu ignore ; la fenêtre qui en règle un autre renvoie la liste
//! entière, et ce manquant avec. Le refuser rendrait impossible de
//! toucher aux autres sans le perdre.

use serde_json::json;
use svarog_render::EffectBook;
use svarog_timeline::{ClipId, ExtensionEffect, Timeline};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

use super::params::{ClipSetting, Edit, Op, Ranked};

/// Le paramètre d'un refus.
const PARAMETER: &str = "extension_effects";
/// Le plus d'effets d'extension sur un clip.
const MOST: usize = 16;

/// `edit`, chaque liste d'effets d'extension jugée contre `book`.
///
/// # Errors
///
/// `invalid_params` pour une liste trop longue, un effet inconnu ou une
/// valeur refusée.
pub(super) fn checked(
    edit: &Edit,
    timeline: &Timeline,
    book: &EffectBook,
) -> Result<(), ToolError> {
    match edit {
        Edit::One(op) => judged(op, timeline, book),
        Edit::Batch(ops) => ops
            .iter()
            .try_for_each(|ranked: &Ranked| judged(&ranked.op, timeline, book)),
    }
}

/// Juge la liste que `op` écrit, s'il en écrit une.
fn judged(op: &Op, timeline: &Timeline, book: &EffectBook) -> Result<(), ToolError> {
    let Op::SetClip(clip, ClipSetting::Extensions(effects)) = op else {
        return Ok(());
    };
    if effects.len() > MOST {
        return Err(refused(format!("{PARAMETER} : {MOST} effets au plus")));
    }
    let placed = placed(timeline, *clip);
    for (rank, effect) in effects.iter().enumerate() {
        if placed.contains(effect) {
            continue;
        }
        book.judge(effect)
            .map_err(|why| refused(format!("{PARAMETER}[{rank}] : {why}")))?;
    }
    Ok(())
}

/// Les effets d'extension que le clip `clip` porte déjà.
fn placed(timeline: &Timeline, clip: ClipId) -> &[ExtensionEffect] {
    timeline
        .clip(clip)
        .map_or(&[], |(_, placed)| placed.extension_effects.as_slice())
}

/// Le refus `message`, le paramètre nommé.
fn refused(message: String) -> ToolError {
    tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": PARAMETER }))
}
