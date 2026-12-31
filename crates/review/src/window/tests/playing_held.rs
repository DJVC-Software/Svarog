//! La lecture qui part au premier morceau prêt (SV-454), contre le
//! bouchon et le lecteur de `playing.rs` : elle part quand le morceau sous
//! la tête de lecture l'est, attend sur sa dernière image le morceau qui
//! ne l'est pas encore, et repart seule quand le suivi le dit prêt.

use std::time::Duration;

use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::export::ticked;
use super::playing::{FILE, answer, asked, playhead, previews, reading, rolling, still};
use super::{Shown, TestResult};
use crate::client::tests::bench::{like_main, outcome};
use crate::client::tests::stub::Reply;
use crate::domain::Reading;

/// Les appels `play` qui laissent le second morceau en rendu : de quoi
/// tenir la lecture à sa jointure plus d'une demi-seconde d'horloge.
const HELD: usize = 6;

/// `preview` op `play` : le premier morceau prêt dès la première réponse,
/// le second après [`HELD`] appels ; le reste comme `main`.
fn halting(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    if params["name"] != "preview" {
        return like_main(method, params);
    }
    outcome(&answer([true, previews(seen) >= HELD]), false)
}

/// LE CRITÈRE : la lecture part dès la première réponse, le second
/// morceau encore en rendu ; arrivée à sa jointure, elle s'y tient — la
/// tête de lecture immobile, la dernière image du premier morceau
/// toujours montrée, la lecture toujours en cours — jusqu'à ce que le
/// suivi le dise prêt, puis repart seule jusqu'au bout.
///
/// Les mutations qu'elle tue : la lecture qui attend que tout soit rendu
/// (`domain/playback/flight.rs`), le suivi arrêté une fois la lecture
/// partie, l'horloge qui court au-delà de l'horizon du lecteur
/// (`window/deck/roll.rs`), le moniteur vidé pendant l'attente.
#[test]
fn the_reading_starts_on_the_first_ready_piece_and_waits_on_its_last_image() -> TestResult {
    let mut shown = Shown::seeing(halting)?;
    rolling(&mut shown)?;
    assert_eq!(asked(&shown), 1, "partie sur la première réponse");
    let joint = Timecode::new(1, 2)?;
    ticked(&mut shown, |shown| playhead(shown) == Some(joint))?;
    for _ in 0..8 {
        shown.harness.step();
        std::thread::sleep(Duration::from_millis(2));
    }
    assert_eq!(playhead(&shown), Some(joint), "la tête de lecture attend");
    let held = still(&shown).ok_or("aucune image pendant l'attente")?;
    assert!(held < joint, "image de {held} montrée à la jointure");
    assert!(matches!(reading(&shown), Some(Reading::Rolling { .. })));
    ticked(&mut shown, |shown| reading(shown) == Some(Reading::Stopped))?;
    assert!(
        asked(&shown) > HELD,
        "le suivi a continué pendant la lecture"
    );
    assert_eq!(playhead(&shown), Some(Timecode::new(1, 1)?));
    Ok(())
}

/// `preview` op `play` : le premier morceau prêt, le second en rendu,
/// pour trois appels ; puis un autre montage — d'autres morceaux, une
/// retouche faite ailleurs —, tout prêt.
fn retouched(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    if params["name"] != "preview" {
        return like_main(method, params);
    }
    if previews(seen) < 3 {
        return outcome(&answer([true, false]), false);
    }
    let other = json!({ "status": "ready", "duration": "1/1", "width": 2, "height": 2,
        "sources": [{ "media_id": "1", "file": FILE }],
        "pieces": [
            { "file": "/lecture/c.mp4", "start": "0/1", "end": "1/2", "ready": true },
            { "file": "/lecture/d.mp4", "start": "1/2", "end": "1/1", "ready": true },
        ] });
    outcome(&other, false)
}

/// Un montage changé pendant la lecture relance le lecteur sur ses
/// morceaux, là où la lecture en est, l'image montrée gardée jusqu'à la
/// première du nouveau lecteur.
///
/// La mutation qu'elle tue, dans `window/deck.rs` : les morceaux d'un
/// autre montage passés au lecteur comme s'ils étaient ceux du premier.
#[test]
fn a_montage_changed_while_reading_relaunches_the_player_where_it_is() -> TestResult {
    let mut shown = Shown::seeing(retouched)?;
    rolling(&mut shown)?;
    ticked(&mut shown, |shown| shown.tapes.plays().len() == 2)?;
    let plays = shown.tapes.plays();
    let again = plays
        .last()
        .map(|(_, from)| *from)
        .ok_or("aucune relance")?;
    assert!(again > Timecode::ZERO, "relancé de {again}");
    assert!(still(&shown).is_some(), "le moniteur vidé à la relance");
    assert_eq!(shown.tapes.stopped(), 1, "le premier lecteur lâché");
    Ok(())
}
