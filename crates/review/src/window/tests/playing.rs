//! La lecture du montage (SV-366), contre le bouchon et un lecteur qui
//! fabrique ses images : Espace demande `preview` op `play`, en suit le
//! rendu, lit le fichier rendu depuis la tête de lecture, la fait avancer,
//! et l'arrête ; une tête de lecture déplacée l'arrête aussi, et la fin du
//! montage de même.
//!
//! L'écran est l'étroit du harnais : aucune image fixe n'y est demandée, et
//! seule la lecture parle à `preview`. Chaque image du harnais avance
//! l'horloge d'egui d'un soixante-quatrième de seconde.

use std::time::Duration;

use egui::Key;
use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::export::ticked;
use super::{Shown, TestResult};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::domain::{Phase, Reading};

/// La source que le bouchon dit décodée.
pub(super) const FILE: &str = "/lecture/son.wav";

/// La réponse de `preview` op `play` pour un montage d'une seconde en
/// deux morceaux, dont `ready` disent lesquels sont finis, sous un son fini.
pub(super) fn answer(ready: [bool; 2]) -> Value {
    let status = if ready == [true, true] {
        "ready"
    } else {
        "rendering"
    };
    json!({ "status": status, "percent": 40, "duration": "1/1", "width": 2, "height": 2,
            "sources": [{ "media_id": "1", "file": FILE }],
            "pieces": [
                { "file": "/lecture/a.mp4", "start": "0/1", "end": "1/2", "ready": ready[0] },
                { "file": "/lecture/b.mp4", "start": "1/2", "end": "1/1", "ready": ready[1] },
            ] })
}

/// Combien d'appels `preview` le bouchon a déjà reçus.
pub(super) fn previews(seen: &[(String, Value)]) -> usize {
    seen.iter()
        .filter(|(_, sent)| sent["name"] == "preview")
        .count()
}

/// `preview` op `play` comme `svarog-mcp` le rend : le premier appel rend
/// le montage en cours de rendu, rien de lisible, les suivants tout fini,
/// d'une seconde ; le reste comme `main`.
pub(super) fn rendering(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    if params["name"] != "preview" {
        return like_main(method, params);
    }
    if previews(seen) == 0 {
        return outcome(&answer([false, false]), false);
    }
    outcome(&answer([true, true]), false)
}

/// Combien d'op `play` le bouchon a reçues.
pub(super) fn asked(shown: &Shown) -> usize {
    let record = shown.stub.record();
    let play = |(_, params): &&(String, Value)| {
        params["name"] == "preview" && params["arguments"]["op"] == "play"
    };
    record.requests.iter().filter(play).count()
}

/// Ce que la lecture du modèle dit.
pub(super) fn reading(shown: &Shown) -> Option<Reading> {
    let window = shown.harness.state().as_ref()?;
    Some(window.review.playback().reading().clone())
}

/// La tête de lecture de la fenêtre.
pub(super) fn playhead(shown: &Shown) -> Option<Timecode> {
    Some(shown.harness.state().as_ref()?.sight.playhead)
}

/// L'instant de l'image que la lecture montre.
pub(super) fn still(shown: &Shown) -> Option<Timecode> {
    let window = shown.harness.state().as_ref()?;
    window.deck.still().map(|(shot, _)| shot.at)
}

/// `frames` images, chacune attendant un instant la réponse qui viendrait :
/// le bouchon retient chacune 20 ms, et le suivi d'un rendu attend une
/// demi-seconde d'horloge, que ces images comptent.
fn idle(shown: &mut Shown, frames: usize) {
    for _ in 0..frames {
        shown.harness.step();
        let _ = shown.rings.recv_timeout(Duration::from_millis(5));
    }
}

/// Des images jusqu'à la scène lue.
pub(super) fn attached(shown: &mut Shown) -> TestResult {
    shown.until(|shown| {
        let window = shown.harness.state().as_ref();
        window.is_some_and(|window| matches!(window.review.phase(), Phase::Attached(_)))
    })
}

/// La scène lue, Espace pressé, puis des images jusqu'à ce que la lecture
/// parte.
pub(super) fn rolling(shown: &mut Shown) -> TestResult {
    attached(shown)?;
    shown.harness.key_press(Key::Space);
    ticked(shown, |shown| still(shown).is_some())
}

/// LE CRITÈRE : Espace demande la lecture, en suit le rendu jusqu'au
/// fichier fini, le lit depuis la tête de lecture, et la tête de lecture
/// avance avec les images qu'il montre.
///
/// Les mutations qu'elle tue, dans `window/deck.rs` et
/// `domain/playback/flight.rs` : le rendu jamais suivi ; la tête de lecture
/// laissée où elle était ; l'image montrée prise d'avance sur l'horloge.
#[test]
fn space_plays_the_rendered_montage_from_the_playhead_and_moves_it() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    rolling(&mut shown)?;
    assert_eq!(asked(&shown), 2, "un rendu suivi, puis le fichier");
    let plays = shown.tapes.plays();
    assert_eq!(plays, [(FILE.to_owned(), Timecode::ZERO)]);
    let first = playhead(&shown).ok_or("aucune fenêtre")?;
    for _ in 0..16 {
        shown.harness.step();
    }
    let later = playhead(&shown).ok_or("aucune fenêtre")?;
    assert!(later > first, "{later} après {first}");
    let shown_at = still(&shown).ok_or("aucune image")?;
    assert!(shown_at <= later, "image de {shown_at} montrée à {later}");
    Ok(())
}

/// LE CRITÈRE : Espace pendant la lecture l'arrête, lâche le lecteur, et
/// laisse la tête de lecture où la lecture l'a menée ; Espace de nouveau
/// relit depuis là.
///
/// La mutation qu'elle tue, dans `domain/playback/flight.rs` : Espace qui
/// relance au lieu d'arrêter.
#[test]
fn space_again_stops_the_reading_where_it_is_and_plays_from_there() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    rolling(&mut shown)?;
    for _ in 0..16 {
        shown.harness.step();
    }
    shown.harness.key_press(Key::Space);
    shown.harness.step();
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert_eq!(shown.tapes.stopped(), 1);
    let stopped_at = playhead(&shown).ok_or("aucune fenêtre")?;
    assert!(stopped_at > Timecode::ZERO);
    shown.harness.key_press(Key::Space);
    ticked(&mut shown, |shown| shown.tapes.plays().len() == 2)?;
    let again = shown.tapes.plays().last().map(|(_, from)| *from);
    assert_eq!(again, Some(stopped_at));
    Ok(())
}

/// Une tête de lecture déplacée à la main pendant la lecture l'arrête là
/// où on l'a posée : Début la ramène à zéro, et y reste.
///
/// La mutation qu'elle tue, dans `window/deck.rs` : la tête de lecture de
/// la main écrasée par celle de la lecture.
#[test]
fn moving_the_playhead_by_hand_stops_the_reading_there() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    rolling(&mut shown)?;
    for _ in 0..16 {
        shown.harness.step();
    }
    shown.harness.key_press(Key::Home);
    shown.harness.step();
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert_eq!(playhead(&shown), Some(Timecode::ZERO));
    assert_eq!(shown.tapes.stopped(), 1);
    Ok(())
}

/// La lecture s'arrête d'elle-même à la fin du montage, la tête de lecture
/// posée sur la fin.
///
/// La mutation qu'elle tue, dans `window/deck.rs` : une lecture qui court
/// au-delà de la durée que le serveur a dite.
#[test]
fn the_reading_stops_at_the_end_of_the_montage() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    rolling(&mut shown)?;
    for _ in 0..80 {
        shown.harness.step();
    }
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert_eq!(playhead(&shown), Some(Timecode::new(1, 1)?));
    assert_eq!(shown.tapes.stopped(), 1);
    Ok(())
}

/// Espace pendant le rendu l'abandonne : la réponse qui arrive ensuite,
/// fichier fini compris, ne lance aucune lecture.
///
/// La mutation qu'elle tue, dans `domain/playback/flight.rs` : la réponse
/// d'un appel en vol lue sans regarder si la lecture est encore demandée.
#[test]
fn space_during_the_render_abandons_the_reading() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    attached(&mut shown)?;
    shown.harness.key_press(Key::Space);
    shown.harness.key_press(Key::Space);
    ticked(&mut shown, |shown| asked(shown) == 1)?;
    idle(&mut shown, 64);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert_eq!(asked(&shown), 1, "aucun suivi d'une lecture abandonnée");
    assert!(shown.tapes.plays().is_empty());
    Ok(())
}

/// Une tête de lecture déplacée pendant le rendu abandonne la lecture :
/// elle ne partira pas d'un instant que la main a quitté.
///
/// La mutation qu'elle tue, dans `window/deck.rs` : seule la lecture en
/// cours regardée, et non le rendu qui la précède.
#[test]
fn moving_the_playhead_during_the_render_abandons_the_reading() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    attached(&mut shown)?;
    shown.harness.key_press(Key::Space);
    shown.harness.key_press(Key::ArrowRight);
    idle(&mut shown, 64);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert!(shown.tapes.plays().is_empty());
    Ok(())
}
