//! La timeline vide le dit (SV-388), et se tait dès qu'un clip s'y pose.

use egui_kittest::kittest::Queryable;
use serde_json::json;

use super::lanes::tracks;
use super::{NO_MEDIA, Sight, TestResult, drawn, scene};
use crate::window::timeline::hint::EMPTY;

/// Les quatre pistes d'un projet neuf, sans clip ni titre.
fn fresh() -> String {
    let track = |id: &str, kind: &str, name: &str| json!({ "track_id": id, "kind": kind, "name": name, "muted": false, "locked": false });
    json!({
        "duration": "0/1", "frame_rate": "25/1", "resolution": { "width": 1920, "height": 1080 },
        "tracks": [track("1", "video", "Vidéo"), track("2", "text", "Titres"),
                   track("3", "audio", "Voix"), track("4", "audio", "Musique")],
        "clips": [], "layers": [], "transitions": [], "markers": [], "next_cursor": null,
    })
    .to_string()
}

/// LE CRITÈRE : les pistes d'un projet neuf, toutes vides, montrent
/// comment y mettre un premier média ; une piste qui porte un clip, non.
///
/// Les mutations qu'elle tue, dans `window/timeline/hint.rs` :
/// l'indication jamais posée ; posée sur une timeline qui porte déjà un
/// clip.
#[test]
fn an_empty_timeline_says_how_to_add_a_first_medium() -> TestResult {
    let mut empty = drawn(scene(&fresh(), NO_MEDIA)?, Sight::default());
    empty.run();
    assert!(empty.query_by_label(EMPTY).is_some(), "aucune indication");
    let mut filled = drawn(scene(&tracks(&["V1"]), NO_MEDIA)?, Sight::default());
    filled.run();
    assert!(
        filled.query_by_label(EMPTY).is_none(),
        "indication sur un clip"
    );
    Ok(())
}
