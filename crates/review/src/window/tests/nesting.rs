//! Imbriquer et désimbriquer depuis la fenêtre (SV-525) : Ctrl+G et
//! Ctrl+Maj+G, le menu du clic droit, chacun un seul `timeline_edit`.
//!
//! Le projet est celui de la vidéo de test (`mouse.rs`) : sur V1, plan1
//! (clip 6, média 0) et plan2 (clip 7, média 1). Le bouchon fait, à la
//! demande, du média 1 un bloc imbriqué nommé « Bloc 1 ».

use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};

use super::mouse::{accepts, edits, quiet};
use super::selection::{click, from_menu, key, shown};
use super::{Shown, TestResult};
use crate::client::tests::bench::{TEST_MEDIA, outcome};
use crate::client::tests::stub::Reply;

/// Ctrl+Maj+G.
const ALL: Modifiers = Modifiers::COMMAND.plus(Modifiers::SHIFT);

/// [`accepts`], le média 1 étant un bloc imbriqué prêt.
fn blocked(method: &str, params: &Value) -> Reply {
    nested(method, params, "ready")
}

/// [`accepts`], le média 1 étant un bloc qui se pré-rend.
fn rendering(method: &str, params: &Value) -> Reply {
    nested(method, params, "rendering")
}

/// [`accepts`], le média 1 étant un bloc imbriqué à l'état `state`.
fn nested(method: &str, params: &Value, state: &str) -> Reply {
    if params["name"] != "media_list" {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_MEDIA) else {
        return Reply::Error;
    };
    if let Some(rows) = page["media"].as_array_mut() {
        for row in rows.iter_mut().filter(|row| row["id"] == "1") {
            row["file_name"] = json!("Bloc 1");
            row["nested"] = json!({ "name": "Bloc 1", "state": state });
        }
    }
    outcome(&page, false)
}

/// La scène où plan2 est un bloc imbriqué.
fn with_block() -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = shown(blocked)?;
    shown.until_shown("Bloc 1")?;
    Ok(shown)
}

/// LE CRITÈRE : plan1 et plan2 choisis, Ctrl+G les imbrique d'un seul
/// `nest`.
///
/// La mutation qu'elle tue, dans `window/grip/keyed.rs` : Ctrl+G lu sous
/// Ctrl+Maj+G, qui désimbriquerait au lieu d'imbriquer.
#[test]
fn command_g_nests_the_selection_in_one_call() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    click(&mut shown, "plan2.mp4", Modifiers::SHIFT);
    key(&mut shown, Modifiers::COMMAND, Key::G)?;
    let nest = json!({ "op": "nest", "clip_ids": ["6", "7"] });
    assert_eq!(edits(&shown), [nest]);
    Ok(())
}

/// LE CRITÈRE : le bloc choisi, Ctrl+Maj+G le désimbrique d'un seul
/// `unnest`.
///
/// La mutation qu'elle tue, dans `domain/edit/nesting.rs` : un bloc que la
/// fenêtre ne reconnaît pas à son média.
#[test]
fn command_shift_g_unnests_the_chosen_block() -> TestResult {
    let mut shown = with_block()?;
    click(&mut shown, "Bloc 1", Modifiers::NONE);
    key(&mut shown, ALL, Key::G)?;
    let unnest = json!({ "op": "unnest", "clip_id": "7" });
    assert_eq!(edits(&shown), [unnest]);
    Ok(())
}

/// LE CRITÈRE : Ctrl+Maj+G sur un clip ordinaire n'écrit rien.
///
/// La mutation qu'elle tue : `Edit::unnest` qui part sur tout clip, et
/// que le serveur refuserait.
#[test]
fn an_ordinary_clip_is_not_unnested() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    shown.harness.key_press_modifiers(ALL, Key::G);
    shown.harness.step();
    assert!(quiet(&shown), "un appel est parti");
    assert!(edits(&shown).is_empty());
    Ok(())
}

/// LE CRITÈRE : sur un bloc, le menu du clic droit dit « Désimbriquer le
/// bloc » à la place d'« Imbriquer », et le désimbrique.
///
/// La mutation qu'elle tue, dans `window/grip/menu.rs` : l'entrée qui ne
/// se change pas sur un bloc.
#[test]
fn the_right_click_menu_unnests_a_block() -> TestResult {
    let mut shown = with_block()?;
    from_menu(&mut shown, "Bloc 1", "Désimbriquer le bloc Ctrl+Maj+G")?;
    let unnest = json!({ "op": "unnest", "clip_id": "7" });
    assert_eq!(edits(&shown), [unnest]);
    Ok(())
}

/// LE CRITÈRE : un bloc dont le pré-rendu tourne le dit sur son pavé ;
/// prêt, il ne dit plus rien.
///
/// La mutation qu'elle tue, dans `window/stacked.rs` : le voile posé sur
/// un bloc prêt, ou oublié sur un bloc qui se pré-rend.
#[test]
fn a_block_being_rendered_says_so_on_its_tile() -> TestResult {
    let mut shown = shown(rendering)?;
    shown.until_shown("Bloc 1")?;
    assert!(shown.harness.query_by_label("pré-rendu…").is_some());
    let shown = with_block()?;
    assert!(shown.harness.query_by_label("pré-rendu…").is_none());
    Ok(())
}
