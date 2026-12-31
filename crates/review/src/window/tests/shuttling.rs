//! J, K, L et la boucle (SV-481), contre le bouchon et le lecteur de
//! `playing.rs`, qui fabrique ses images le long du chemin que la fenêtre
//! lui donne : chaque transition de la lecture, et le raccord de la
//! boucle à l'image près.
//!
//! Le montage lu dure dix secondes à 24 i/s, la cadence de la scène du
//! bouchon, en deux morceaux de cinq ; chaque image du harnais avance
//! l'horloge d'un soixante-quatrième de seconde, moins qu'une trame :
//! aucune trame n'est sautée.

use egui::{Key, Modifiers};
use serde_json::{Value, json};
use svarog_timeline::{FrameRate, Timecode};

use super::export::ticked;
use super::playing::{FILE, attached, playhead, reading, still};
use super::{Shown, TestResult};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::domain::{Reading, Shuttle};

/// L'instant de la trame `frame` à 24 i/s.
fn frame(frame: i64) -> Result<Timecode, Box<dyn std::error::Error>> {
    Ok(Timecode::from_frames(frame, FrameRate::FPS_24)?)
}

/// `preview` op `play` : un montage de dix secondes en deux morceaux de
/// cinq, sous un son fini ; le premier prêt si `first`, le second
/// toujours.
fn long(method: &str, params: &Value, first: bool) -> Reply {
    if params["name"] != "preview" {
        return like_main(method, params);
    }
    let answer = json!({ "status": if first { "ready" } else { "rendering" },
        "percent": 50, "duration": "10/1", "width": 2, "height": 2,
        "sources": [{ "media_id": "1", "file": FILE }],
        "pieces": [
            { "file": "/lecture/a.mp4", "start": "0/1", "end": "5/1", "ready": first },
            { "file": "/lecture/b.mp4", "start": "5/1", "end": "10/1", "ready": true },
        ] });
    outcome(&answer, false)
}

/// Le montage de dix secondes, tout prêt.
fn rendering(method: &str, params: &Value, _seen: &[(String, Value)]) -> Reply {
    long(method, params, true)
}

/// `modifiers`+`key`, puis une image.
fn key(shown: &mut Shown, modifiers: Modifiers, key: Key) {
    shown.harness.key_press_modifiers(modifiers, key);
    shown.harness.step();
}

/// La tête de lecture menée de `count` trames à droite.
fn right(shown: &mut Shown, count: usize) {
    for _ in 0..count {
        key(shown, Modifiers::NONE, Key::ArrowRight);
    }
}

/// Le sens et la vitesse de la dernière lecture lancée.
fn last(shown: &Shown) -> Option<Shuttle> {
    shown.tapes.courses().last().map(|course| course.shuttle)
}

/// Des images jusqu'à ce que la lecture parte.
fn started(shown: &mut Shown) -> TestResult {
    ticked(shown, |shown| still(shown).is_some())
}

/// LE CRITÈRE : L lit, chaque L de plus double la vitesse jusqu'à ×8, et
/// le moniteur la dit ; K arrête.
///
/// Les mutations qu'elle tue : L qui relance sans accélérer
/// (`window/deck/drive.rs`), la vitesse jamais donnée au lecteur
/// (`window/deck.rs`), le moniteur muet (`window/monitor/shuttle.rs`).
#[test]
fn l_doubles_the_speed_up_to_eight_and_the_monitor_says_it() -> TestResult {
    let mut shown = Shown::wide_seeing(rendering)?;
    attached(&mut shown)?;
    key(&mut shown, Modifiers::NONE, Key::L);
    started(&mut shown)?;
    assert_eq!(last(&shown), Some(Shuttle::FORWARD));
    assert!(shown.shows("Vitesse ×1"));
    let mut speeds = Vec::new();
    for _ in 0..4 {
        key(&mut shown, Modifiers::NONE, Key::L);
        speeds.push(last(&shown).map(Shuttle::speed));
    }
    assert_eq!(speeds, [2, 4, 8, 8].map(Some));
    assert!(shown.shows("Vitesse ×8"), "{:?}", shown.harness.root());
    key(&mut shown, Modifiers::NONE, Key::K);
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert!(!shown.shows("Vitesse ×8"));
    Ok(())
}

/// LE CRITÈRE : J lit en arrière depuis la tête de lecture, qui recule
/// avec les images montrées ; J de nouveau, ×2 ; L repart en avant à ×1.
///
/// Les mutations qu'elle tue : J qui arrête au lieu de lire, la tête de
/// lecture qui avance en arrière (`window/deck/roll.rs`).
#[test]
fn j_reads_backward_and_the_playhead_goes_down() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    attached(&mut shown)?;
    right(&mut shown, 20);
    key(&mut shown, Modifiers::NONE, Key::J);
    started(&mut shown)?;
    assert_eq!(last(&shown), Some(Shuttle::toward(true)));
    let first = playhead(&shown).ok_or("aucune fenêtre")?;
    assert!(first < frame(20)?, "{first}");
    for _ in 0..8 {
        shown.harness.step();
    }
    let later = playhead(&shown).ok_or("aucune fenêtre")?;
    assert!(later < first, "{later} après {first}");
    let shown_at = still(&shown).ok_or("aucune image")?;
    assert!(shown_at >= later, "image de {shown_at} montrée à {later}");
    key(&mut shown, Modifiers::NONE, Key::J);
    assert_eq!(last(&shown).map(Shuttle::speed), Some(2));
    key(&mut shown, Modifiers::NONE, Key::L);
    assert_eq!(last(&shown), Some(Shuttle::FORWARD));
    Ok(())
}

/// LE CRITÈRE : K tenu, L avance d'une trame et J recule d'une, sans
/// rien lire ; pendant une lecture, ils l'arrêtent d'abord.
///
/// La mutation qu'elle tue : K+L lu comme L, qui lancerait la lecture
/// (`window/keys.rs`).
#[test]
fn k_held_with_l_or_j_steps_one_frame() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    attached(&mut shown)?;
    shown.harness.key_down(Key::K);
    key(&mut shown, Modifiers::NONE, Key::L);
    key(&mut shown, Modifiers::NONE, Key::L);
    assert_eq!(playhead(&shown), Some(frame(2)?));
    key(&mut shown, Modifiers::NONE, Key::J);
    shown.harness.key_up(Key::K);
    shown.harness.step();
    assert_eq!(playhead(&shown), Some(frame(1)?));
    assert_eq!(reading(&shown), Some(Reading::Stopped));
    assert!(shown.tapes.plays().is_empty());
    Ok(())
}

/// LE CRITÈRE de la boucle, à l'image près : l'entrée en 0,2 s, la sortie
/// en 0,6 s, Ctrl+L puis L depuis le début lisent de l'entrée ; la tête
/// de lecture ne quitte jamais l'intervalle, et la trame qui suit la
/// dernière avant la sortie est celle de l'entrée, sans trame sautée ni
/// répétée. La lecture ne s'arrête pas d'elle-même.
///
/// Les mutations qu'elle tue : la boucle jamais donnée au lecteur, une
/// lecture partie de la tête de lecture hors de la boucle, un tour qui
/// saute ou répète une trame (`domain/route.rs`, `window/deck/roll.rs`).
#[test]
fn the_loop_reads_from_in_to_out_and_starts_again_at_in() -> TestResult {
    let mut shown = Shown::seeing(rendering)?;
    attached(&mut shown)?;
    right(&mut shown, 5);
    key(&mut shown, Modifiers::NONE, Key::I);
    right(&mut shown, 10);
    key(&mut shown, Modifiers::NONE, Key::O);
    key(&mut shown, Modifiers::COMMAND, Key::L);
    key(&mut shown, Modifiers::NONE, Key::Home);
    key(&mut shown, Modifiers::NONE, Key::L);
    started(&mut shown)?;
    assert_eq!(
        shown.tapes.plays().last().map(|(_, from)| *from),
        Some(frame(5)?)
    );
    let mut seen: Vec<Timecode> = Vec::new();
    for _ in 0..96 {
        shown.harness.step();
        let at = playhead(&shown).ok_or("aucune fenêtre")?;
        if seen.last() != Some(&at) {
            seen.push(at);
        }
    }
    let within = frame(5)?..frame(15)?;
    assert!(seen.iter().all(|at| within.contains(at)), "{seen:?}");
    let wrap = seen
        .windows(2)
        .position(|pair| pair[1] < pair[0])
        .ok_or("aucun tour")?;
    assert_eq!(seen[wrap..wrap + 2], [frame(14)?, frame(5)?]);
    assert!(matches!(reading(&shown), Some(Reading::Rolling { .. })));
    Ok(())
}

/// Le montage de dix secondes, son premier morceau toujours en rendu.
fn first_missing(method: &str, params: &Value, _seen: &[(String, Value)]) -> Reply {
    long(method, params, false)
}

/// LE CRITÈRE de l'image en arrière : partie du second morceau, à six
/// secondes, la lecture arrière s'arrête sur sa première trame, le premier étant encore
/// en rendu, et la fenêtre dit lequel elle attend au lieu de figer.
///
/// La mutation qu'elle tue : l'attente sans un mot (`window/deck/roll.rs`).
#[test]
fn a_missing_piece_backward_is_said_instead_of_freezing() -> TestResult {
    let mut shown = Shown::seeing(first_missing)?;
    attached(&mut shown)?;
    for _ in 0..6 {
        key(&mut shown, Modifiers::SHIFT, Key::ArrowRight);
    }
    key(&mut shown, Modifiers::NONE, Key::J);
    started(&mut shown)?;
    ticked(&mut shown, |shown| {
        let window = shown.harness.state().as_ref();
        window.is_some_and(|window| window.deck.waiting().is_some())
    })?;
    let window = shown.harness.state().as_ref().ok_or("aucune fenêtre")?;
    assert_eq!(window.deck.waiting(), Some(Timecode::ZERO));
    assert_eq!(playhead(&shown), Some(frame(119)?));
    assert_eq!(still(&shown), Some(frame(120)?));
    assert!(matches!(reading(&shown), Some(Reading::Rolling { .. })));
    Ok(())
}
