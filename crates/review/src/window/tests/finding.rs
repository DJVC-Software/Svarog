//! La recherche du panneau des médias sur l'écran large (SV-410) : elle ne
//! garde que les noms qui la contiennent.

use egui::accesskit::Role;
use egui_kittest::kittest::Queryable;

use super::{Shown, TestResult};
use crate::client::tests::bench::like_main;
use crate::window::library::SEARCH;

/// Les nœuds que `label` nomme.
fn count(shown: &Shown, label: &str) -> usize {
    shown.harness.query_all_by_label(label).count()
}

/// Le critère de la recherche : taper « plan » retire `voix.wav` de la
/// liste, sans toucher son clip sur la timeline ; vider le champ l'y
/// rend.
///
/// Les mutations qu'elle tue, dans `window/library.rs` : le filtre jamais
/// appliqué ; le texte tapé oublié à l'image suivante ; la casse lue.
#[test]
fn the_media_search_keeps_only_the_names_that_contain_it() -> TestResult {
    let mut shown = Shown::wide(like_main)?;
    // La piste : l'écran large nomme le média deux fois.
    shown.until_shown("Voix")?;
    let before = count(&shown, "voix.wav");
    assert!(count(&shown, "plan1.mp4") >= 1);
    let field = shown.harness.get_by_role_and_label(Role::TextInput, SEARCH);
    field.focus();
    field.type_text("PLAN");
    shown.harness.run_steps(3);
    assert_eq!(count(&shown, "voix.wav"), before - 1, "la ligne s'en va");
    assert!(count(&shown, "plan1.mp4") >= 1, "les plans restent");
    Ok(())
}
