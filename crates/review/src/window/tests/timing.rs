//! Le temps d'un clip au clic droit (SV-428) : figer l'image à la tête de
//! lecture, lire à l'envers, rejouer en rampe, chacun en un seul
//! `timeline_edit`.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : sur V1 (piste
//! 4), plan2 (clip 7, média 1) en [3, 6) s, jouant [1/2, 7/2) de son
//! média. 40 pixels par seconde.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::TestResult;
use super::keyed::click_at;
use super::mouse::{accepts, edits, on, press, release};
use super::selection::{from_menu, shown};
use super::titles::retype;

/// LE CRITÈRE : la tête de lecture en 4 s, « Figer l'image » sur plan2 :
/// un seul lot, la coupe en 4 s puis la trame que plan2 y montre — 3/2 s
/// de son média — figée deux secondes, ce qui suit reculant sur toutes
/// les pistes.
///
/// Les mutations qu'elle tue, dans `domain/edit/playback.rs` : la trame
/// lue au début du clip et non à la tête de lecture, la coupe oubliée, le
/// recul d'une seule piste qui décalerait la voix.
#[test]
fn freezing_cuts_at_the_playhead_and_inserts_the_frame_it_shows() -> TestResult {
    let mut shown = shown(accepts)?;
    click_at(&mut shown, None, 160.0)?;
    from_menu(
        &mut shown,
        "plan2.mp4",
        "Figer l'image à la tête de lecture",
    )?;
    let frozen = json!({
        "op": "insert", "track_id": "4", "at": "4/1",
        "source": { "media_id": "1", "start": "3/2" },
        "freeze": "2/1", "ripple_all_tracks": true,
    });
    let batch = json!({ "op": "batch", "ops": [
        { "op": "split", "track_id": "4", "at": "4/1" },
        frozen,
    ] });
    assert_eq!(edits(&shown), [batch]);
    Ok(())
}

/// « Lire à l'envers » sur plan2 : un seul `set_clip` qui le retourne.
#[test]
fn the_menu_reverses_the_clip_it_opened_on() -> TestResult {
    let mut shown = shown(accepts)?;
    from_menu(&mut shown, "plan2.mp4", "Lire à l'envers")?;
    let turned = json!({ "op": "set_clip", "clip_id": "7", "reverse": true });
    assert_eq!(edits(&shown), [turned]);
    Ok(())
}

/// « Vitesse : lent, rapide, lent » sur plan2 : un seul `set_clip` de la
/// rampe du montage.
#[test]
fn the_menu_ramps_the_clip() -> TestResult {
    let mut shown = shown(accepts)?;
    from_menu(&mut shown, "plan2.mp4", "Vitesse : lent, rapide, lent")?;
    let ramped = json!({ "op": "set_clip", "clip_id": "7", "ramp": "montage" });
    assert_eq!(edits(&shown), [ramped]);
    Ok(())
}

/// LE CRITÈRE de la durée réglable : plan2 choisi, la tête de lecture en
/// 4 s, « 1 » tapé dans « Figer (s) » de la carte Temps puis Entrée :
/// l'image figée une seconde, par le même lot que le menu.
///
/// La mutation qu'elle tue, dans `window/inspector/timing.rs` : la durée
/// tapée ignorée au profit des deux secondes du menu.
#[test]
fn the_inspector_freezes_for_the_typed_duration() -> TestResult {
    let mut shown = super::Shown::wide(accepts)?;
    shown.until_shown("V1")?;
    click_at(&mut shown, None, 160.0)?;
    let clip = on(&shown, "V1", 200.0)?;
    press(&mut shown, clip, &[]);
    release(&mut shown, clip);
    shown.harness.step();
    if let Some(card) = shown.harness.query_all_by_label("Temps").last() {
        card.scroll_to_me();
    }
    shown.harness.run_steps(20);
    retype(&mut shown, "Figer (s)", "1")?;
    let ops = edits(&shown);
    let batch = ops.last().ok_or("aucun appel")?;
    assert_eq!(batch["ops"][1]["freeze"], json!("1/1"), "{batch}");
    assert_eq!(batch["ops"][1]["at"], json!("4/1"));
    Ok(())
}
