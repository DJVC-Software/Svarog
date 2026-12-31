//! La lecture de l'attache qui voit la timeline bouger à chaque reprise
//! (`client/read.rs`, SV-269) : le constat, et « Relire », qui la reprend.

use std::sync::atomic::AtomicUsize;

use serde_json::{Value, json};

use super::{Mode, Shown, TestResult, said};
use crate::client::tests::ranked::serving;
use crate::client::tests::stub::Reply;

/// Le critère : ni scène ni refus, le constat « projet modifié » et
/// « Relire », rien d'autre dans l'arbre.
///
/// Les mutations qu'elle tue, dans `window.rs` et `domain/phase.rs` : la
/// phase sans « Relire », la fenêtre à relancer ; le constat jamais
/// dessiné.
#[test]
fn an_attach_that_saw_the_timeline_move_shows_projet_modifie_and_relire() -> TestResult {
    fn moving(method: &str, params: &Value) -> Reply {
        static CALLS: AtomicUsize = AtomicUsize::new(0);
        serving(
            method,
            params,
            &CALLS,
            |call| json!({ "history_position": call }),
        )
    }
    let mut shown = Shown::new(Mode::Serve, moving)?;
    shown.until_shown("projet modifié")?;
    assert_eq!(said(&shown), ["projet modifié", "Relire"]);
    Ok(())
}
