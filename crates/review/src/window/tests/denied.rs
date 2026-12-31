//! La fenêtre attachée en HTTP à une porte brute qui refuse le jeton
//! (`client/tests/door.rs`) : le refus se montre tel que la porte l'écrit.

use std::sync::Arc;

use egui_kittest::Harness;

use super::{FRAME, Folders, Tapes, TestResult, Window, named, show};
use crate::client::tests::bench::PATIENCE;
use crate::client::tests::denied::Joined;
use crate::client::tests::door::{Door, REFUSED, refusing};
use crate::domain::Review;

/// Le critère : un mauvais jeton est refusé, et dit tel quel. Dans tout
/// l'arbre, le statut de la porte et son corps, rien d'autre.
///
/// Les mutations qu'elle tue, dans `window.rs` et `domain/phase.rs` : le
/// refus de la porte jamais dessiné ; le corps seul, sans le statut ; un
/// constat ajouté au-dessus ; « Relire » sous un refus que rien ne reprend.
#[test]
fn a_refused_token_shows_only_the_status_and_body_the_door_wrote() -> TestResult {
    let door = Door::open(refusing)?;
    let Joined {
        link,
        rings,
        runtime: _runtime,
    } = Joined::new(&door.url, Some("faux"))?;
    let mut harness = Harness::builder()
        .with_step_dt(FRAME)
        .build_ui_state(show, None);
    let folders = Arc::new(Folders::default());
    let tapes = Arc::new(Tapes::default());
    *harness.state_mut() = Some(Window::new(Review::new(), link, folders, tapes));
    loop {
        harness.step();
        if named(&harness).iter().any(|label| label == REFUSED) {
            break;
        }
        rings
            .recv_timeout(PATIENCE)
            .map_err(|_| format!("refus jamais montré : {:?}", named(&harness)))?;
    }
    assert_eq!(named(&harness), ["401", REFUSED]);
    Ok(())
}
