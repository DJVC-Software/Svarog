//! Les transitions d'extension de `set_transition` (SV-552), jugées avant
//! la commande contre le livre des extensions actives ([`EffectBook`]) :
//! une transition qu'aucune n'apporte est refusée en
//! `unknown_transition_shape`.
//!
//! **Une transition que le projet cite déjà passe sans jugement.** Un
//! projet ouvert sans le paquet d'une de ses transitions la garde, et le
//! rendu la montre en fondu enchaîné ; la fenêtre qui en change la durée
//! repose la même forme. La refuser rendrait sa durée intouchable sans la
//! perdre, comme pour un effet d'extension (`added.rs`).

use serde_json::json;
use svarog_render::EffectBook;
use svarog_timeline::{ExtensionTransition, Timeline, Transition, TransitionKind};

use crate::error::adapter::UNKNOWN_TRANSITION_SHAPE;
use crate::error::{ToolError, tool_error};

use super::params::{Edit, Op, Ranked};

/// `edit`, chaque transition d'extension posée jugée contre `book`.
///
/// # Errors
///
/// `unknown_transition_shape` pour une transition qu'aucune extension
/// active n'apporte et que le projet ne cite pas.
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

/// Juge la transition que `op` pose, si elle vient d'une extension.
fn judged(op: &Op, timeline: &Timeline, book: &EffectBook) -> Result<(), ToolError> {
    let Op::SetTransition(_, Transition { kind, .. }) = op else {
        return Ok(());
    };
    let TransitionKind::Extension(placed) = kind else {
        return Ok(());
    };
    if book.transition(placed).is_some() || cited(timeline, placed) {
        return Ok(());
    }
    let message = format!(
        "kind : aucune extension active n'apporte la transition « {}/{} »",
        placed.extension, placed.transition
    );
    Err(
        tool_error(UNKNOWN_TRANSITION_SHAPE, message).with_details(json!({
            "parameter": "kind",
            "extension": placed.extension.as_str(),
            "transition": placed.transition.as_str(),
        })),
    )
}

/// Vrai si une coupe de `timeline` porte déjà `placed`.
fn cited(timeline: &Timeline, placed: &ExtensionTransition) -> bool {
    timeline.tracks().iter().any(|track| {
        track
            .transitions()
            .values()
            .any(|fade| matches!(&fade.kind, TransitionKind::Extension(cited) if cited == placed))
    })
}
