//! Les points d'entrée et de sortie, l'extraction, Q et W, et les
//! marqueurs sous Maj+flèche (SV-466, `window/points.rs`, `window/keys.rs`).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : 40 pixels par
//! seconde, plans en [0, 3), [3, 6), [6, 9), voix en [1, 11). Un clic dans
//! la règle à 300 pixels pose la tête de lecture en 7,5 s.

use egui::{Key, Modifiers};
use serde_json::{Value, json};

use super::TestResult;
use super::keyed::click_at;
use super::mouse::{accepts, edits, quiet};
use super::selection::{key, shown};
use crate::client::tests::bench::{TEST_100, outcome};
use crate::client::tests::stub::Reply;

/// `{start, duration}` comme le fil l'écrit.
fn range(start: &str, duration: &str) -> Value {
    json!({ "start": start, "duration": duration })
}

/// LE CRITÈRE : I en 3 s, O en 5 s, puis `'` extrait [3, 5) d'un seul
/// `extract`.
///
/// La mutation qu'elle tue, dans `window/points.rs` : l'entrée ou la
/// sortie jamais posée, ou `'` jamais lue.
#[test]
fn i_then_o_then_quote_extracts_between_the_points() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 120.0)?;
    key(&mut shown, Modifiers::NONE, Key::I)?;
    click_at(&mut shown, None, 200.0)?;
    key(&mut shown, Modifiers::NONE, Key::O)?;
    key(&mut shown, Modifiers::NONE, Key::Quote)?;
    let extract = json!({ "op": "extract", "range": range("3/1", "2/1") });
    assert_eq!(edits(&shown), [extract]);
    Ok(())
}

/// Alt+X efface les points : `'` n'a plus rien à extraire.
///
/// La mutation qu'elle tue : Alt+X jamais lu.
#[test]
fn alt_x_clears_the_points() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 120.0)?;
    key(&mut shown, Modifiers::NONE, Key::I)?;
    click_at(&mut shown, None, 200.0)?;
    key(&mut shown, Modifiers::NONE, Key::O)?;
    key(&mut shown, Modifiers::ALT, Key::X)?;
    key(&mut shown, Modifiers::NONE, Key::Quote)?;
    assert!(edits(&shown).is_empty());
    assert!(quiet(&shown));
    Ok(())
}

/// Maj+I ramène la tête de lecture à l'entrée : la coupe de toutes les
/// pistes s'y fait.
///
/// La mutation qu'elle tue : Maj+I lu comme I, qui reposerait l'entrée.
#[test]
fn shift_i_brings_the_playhead_back_to_the_in_point() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 120.0)?;
    key(&mut shown, Modifiers::NONE, Key::I)?;
    click_at(&mut shown, None, 300.0)?;
    key(&mut shown, Modifiers::SHIFT, Key::I)?;
    key(&mut shown, Modifiers::NONE, Key::S)?;
    assert_eq!(edits(&shown), [json!({ "op": "split_all", "at": "3/1" })]);
    Ok(())
}

/// LE CRITÈRE de Q : en 7,5 s, la coupe précédente est en 6 s ; [6, 7,5)
/// part, trou refermé.
///
/// La mutation qu'elle tue, dans `window/points.rs` : Q jamais lu.
#[test]
fn q_removes_from_the_previous_cut_to_the_playhead() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 300.0)?;
    key(&mut shown, Modifiers::NONE, Key::Q)?;
    let extract = json!({ "op": "extract", "range": range("6/1", "3/2") });
    assert_eq!(edits(&shown), [extract]);
    Ok(())
}

/// LE CRITÈRE de W : de 7,5 s à la coupe suivante, en 9 s.
///
/// La mutation qu'elle tue : W lu comme Q.
#[test]
fn w_removes_from_the_playhead_to_the_next_cut() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 300.0)?;
    key(&mut shown, Modifiers::NONE, Key::W)?;
    let extract = json!({ "op": "extract", "range": range("15/2", "3/2") });
    assert_eq!(edits(&shown), [extract]);
    Ok(())
}

/// Le projet de test, un marqueur en 3/2 et un en 15/2.
fn marked(method: &str, params: &Value) -> Reply {
    if params["name"].as_str() != Some("timeline_inspect") {
        return accepts(method, params);
    }
    let Ok(mut page) = serde_json::from_str::<Value>(TEST_100) else {
        return Reply::Error;
    };
    let pin = |id: &str, at: &str, display: &str| {
        json!({ "id": id, "at": at, "at_display": display, "color": "green",
                "label": id, "note": "" })
    };
    page["markers"] = json!([
        pin("40", "3/2", "00:00:01.500"),
        pin("41", "15/2", "00:00:07.500"),
    ]);
    outcome(&page, false)
}

/// LE CRITÈRE des marqueurs : depuis 5 s, Maj+Bas mène au marqueur de
/// 7,5 s, Maj+Haut à celui de 1,5 s ; la coupe s'y fait.
///
/// La mutation qu'elle tue, dans `window/keys.rs` : Maj+Haut et Maj+Bas
/// lus comme Haut et Bas, qui mènent aux coupes.
#[test]
fn shift_arrows_lead_the_playhead_to_the_markers() -> TestResult {
    let mut shown = shown(marked)?;
    click_at(&mut shown, None, 200.0)?;
    key(&mut shown, Modifiers::SHIFT, Key::ArrowDown)?;
    key(&mut shown, Modifiers::NONE, Key::S)?;
    click_at(&mut shown, None, 200.0)?;
    key(&mut shown, Modifiers::SHIFT, Key::ArrowUp)?;
    key(&mut shown, Modifiers::NONE, Key::S)?;
    let cuts = [
        json!({ "op": "split_all", "at": "15/2" }),
        json!({ "op": "split_all", "at": "3/2" }),
    ];
    assert_eq!(edits(&shown), cuts);
    Ok(())
}
