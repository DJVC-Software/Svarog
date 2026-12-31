//! Copier, coller, dupliquer et déplacer plusieurs clips (SV-404) : chaque
//! geste sur la sélection part en un seul `timeline_edit`, un lot
//! (`batch`, SV-403) que le serveur défait d'un seul retour.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : sur V1 (piste
//! 4), plan1 (clip 6, média 0) en [0, 3) s, plan2 (clip 7, média 1) en
//! [3, 6) s, plan3 (clip 8, média 2) en [6, 9) s, chacun jouant [1/2, 7/2)
//! de son média ; sur Voix (piste 5), la voix (clip 9, média 3) en
//! [1, 11) s, jouant [0, 10) du sien. 40 pixels par seconde.

use egui::{Key, Modifiers, vec2};
use serde_json::{Value, json};

use super::TestResult;
use super::keyed::click_at;
use super::mouse::{accepts, edits, on, press, quiet, release};
use super::selection::{click, key, shown};

/// La part que joue chaque plan de V1, du média `media`.
fn plan_source(media: &str) -> Value {
    json!({ "media_id": media, "start": "1/2", "duration": "3/1" })
}

/// LE CRITÈRE : plan2 et la voix choisis, Ctrl+C, la tête de lecture en
/// 7,5 s, Ctrl+V : un seul `batch` de deux `overwrite`, la voix (le premier
/// clip copié, en 1 s) à la tête de lecture sur Voix, plan2 (en 3 s) deux
/// secondes après sur V1.
///
/// Les mutations qu'elle tue, dans `domain/edit/copy.rs` : la copie du
/// seul clip du dernier clic ; les écarts perdus, tous collés à la tête de
/// lecture ; deux appels au lieu d'un lot.
#[test]
fn two_clips_copied_paste_as_one_batch_keeping_gap_and_tracks() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    click(&mut shown, "voix.wav", Modifiers::SHIFT);
    key(&mut shown, Modifiers::COMMAND, Key::C)?;
    click_at(&mut shown, None, 300.0)?;
    key(&mut shown, Modifiers::COMMAND, Key::V)?;
    let voice = json!({ "media_id": "3", "start": "0/1", "duration": "10/1" });
    let batch = json!({ "op": "batch", "ops": [
        { "op": "overwrite", "track_id": "4", "at": "19/2", "source": plan_source("1") },
        { "op": "overwrite", "track_id": "5", "at": "15/2", "source": voice },
    ] });
    assert_eq!(edits(&shown), [batch]);
    Ok(())
}

/// LE CRITÈRE : plan1 et plan2 choisis, Ctrl+D : un seul `batch` de deux
/// `insert`, la copie de plan2 en 6 s d'abord, puis celle de plan1 en 3 s.
///
/// La mutation qu'elle tue : les insertions dans l'ordre de la sélection,
/// où celle d'après plan1 reculerait plan2 avant que sa copie ne se pose.
#[test]
fn two_clips_duplicate_in_one_batch_from_the_latest() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan1.mp4", Modifiers::NONE);
    click(&mut shown, "plan2.mp4", Modifiers::SHIFT);
    key(&mut shown, Modifiers::COMMAND, Key::D)?;
    let batch = json!({ "op": "batch", "ops": [
        { "op": "insert", "track_id": "4", "at": "6/1", "source": plan_source("1") },
        { "op": "insert", "track_id": "4", "at": "3/1", "source": plan_source("0") },
    ] });
    assert_eq!(edits(&shown), [batch]);
    Ok(())
}

/// LE CRITÈRE : plan3 et la voix choisis, plan3 glissé de 12 pixels : un
/// seul `batch` de deux `move`, plan3 en 151/24 s, la voix du même écart
/// de 7/24 s, en 31/24 s sur sa piste.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : l'appui sur un clip
/// choisi qui ne prend que lui.
#[test]
fn dragging_a_chosen_clip_moves_the_selection_in_one_batch() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan3.mp4", Modifiers::NONE);
    click(&mut shown, "voix.wav", Modifiers::SHIFT);
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown.until_answered()?;
    assert!(quiet(&shown), "une réponse de trop");
    let batch = json!({ "op": "batch", "ops": [
        { "op": "move", "clip_id": "8", "track_id": "4", "at": "151/24" },
        { "op": "move", "clip_id": "9", "track_id": "5", "at": "31/24" },
    ] });
    assert_eq!(edits(&shown), [batch]);
    Ok(())
}
