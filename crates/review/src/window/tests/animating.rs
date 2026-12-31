//! La carte « Animation » d'un titre choisi (SV-427) : une vignette
//! cliquée écrit l'entrée et la sortie ensemble, en un seul
//! `text_layer_edit`.
//!
//! Le projet est celui de `lettered.rs` : « Ouverture » habillé, choisi.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::TestResult;
use super::lettered::chosen;
use super::titles::layer_edits;

/// « Pop » à l'entrée d'un titre immobile pose sa durée usuelle, 0,12 s,
/// et écrit la sortie telle qu'elle est : aucune.
///
/// La mutation qu'elle tue, dans `window/inspector/text/moves.rs` : la
/// durée en place (0,5 s) gardée pour un geste neuf.
#[test]
fn a_pop_entrance_sends_its_usual_duration_and_the_exit_as_it_is() -> TestResult {
    let mut shown = chosen()?;
    shown.until_shown("Entrée : Pop")?;
    shown.harness.get_by_label("Entrée : Pop").click();
    shown.harness.step();
    shown.until_answered()?;
    let expected = json!({
        "op": "update", "layer_id": "12",
        "entrance": { "kind": "pop", "duration": "3/25" },
        "exit": { "kind": "none" },
    });
    assert_eq!(layer_edits(&shown), [expected]);
    Ok(())
}
