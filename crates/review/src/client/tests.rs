//! Le client contre un serveur bouchon qui note ce qu'il reçoit
//! (`stub.rs`), mené comme la fenêtre le mènera (`bench.rs`) : la vie de
//! l'attache ici, chaque réponse dans `replies.rs`, la lecture d'un projet
//! dans `reading.rs`, sa reprise sur `invalid_cursor` dans `restart.rs`,
//! ses pages trop lourdes dans `heavy.rs`, un serveur qui ne répond ou
//! n'avance plus dans `stuck.rs`, et dans `frozen.rs` un enfant figé que
//! la fenêtre fermée ne laisse pas vivre. La création d'un projet neuf est
//! dans `creating.rs`. L'écriture d'un geste est dans `writing.rs`, sa
//! garde dans `guarding.rs`, celle d'un titre dans `titling.rs`, celle
//! d'un média posé sur une piste dans `inserting.rs`, l'import d'un dépôt
//! de fichiers dans `importing.rs`, et dans `spoiled.rs` quand sa session
//! ne garde pas ce qui y est entré, la session neuve qu'une sauvegarde
//! refusée impose dans `fresh.rs`, la
//! reprise d'une lecture sur un rang d'historique qui bouge dans
//! `ranked.rs`. Tout cela en attache enfant, la seule qui lise par pages ;
//! la lecture de la ressource du projet et l'écriture sur le serveur
//! partagé sont dans `shared.rs`, l'attache HTTP refusée par la porte du
//! serveur dans `denied.rs`, devant une porte brute (`door.rs`), et son
//! jeton, écrit nulle part, dans `secret.rs`. L'export, son lancement, son
//! suivi et son arrêt, est dans `exporting.rs` ; l'image du moniteur, dans
//! `framing.rs` ; les sous-titres d'une langue, lus et corrigés, dans
//! `captioning.rs`.

pub(crate) mod bench;
pub(crate) mod captioning;
mod covering;
mod creating;
pub(crate) mod denied;
pub(crate) mod door;
pub(crate) mod exporting;
mod framing;
mod fresh;
mod frozen;
mod guarding;
mod heavy;
mod held;
mod importing;
mod inserting;
pub(crate) mod ranked;
mod reading;
mod replies;
mod restart;
mod secret;
mod shared;
mod sounding;
mod spoiled;
pub(crate) mod stub;
mod stuck;
mod titling;
pub(crate) mod writing;

use bench::{Bench, PATIENCE, TestResult, like_main, test_read, two_tools};
use stub::Mode;

use crate::domain::{Call, Delivery};

#[test]
fn a_server_that_passes_initialize_is_ready_before_any_call() -> TestResult {
    let bench = Bench::ready(like_main)?;
    assert!(bench.asked().is_empty(), "{:?}", bench.asked());
    Ok(())
}

#[test]
fn a_server_that_never_passes_initialize_is_lost() -> TestResult {
    let mut bench = Bench::new(Mode::CloseOnInitialize, like_main)?;
    assert_eq!(bench.next()?, Delivery::Lost);
    Ok(())
}

/// Une lecture est un seul appel de la file, et ses requêtes partent une à
/// une : aucune ne double la précédente, ni celle de l'appel d'après.
#[test]
fn calls_leave_one_at_a_time_in_the_order_they_were_queued() -> TestResult {
    let mut bench = Bench::ready(like_main)?;
    // Déposés d'un coup, avant toute réponse : c'est la file qui les
    // retient, pas l'épreuve.
    for call in [Call::ListTools, Call::Read, Call::Read] {
        bench.link.send(call);
    }
    let mut delivered = Vec::new();
    for _ in 0..3 {
        delivered.push(bench.next()?);
    }
    assert_eq!(delivered, [two_tools(), test_read()?, test_read()?]);
    let session = [
        "project_open",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    let expected: Vec<&str> = ["tools/list"]
        .into_iter()
        .chain(session)
        .chain(session)
        .collect();
    assert_eq!(bench.asked(), expected);
    assert_eq!(bench.stub.record().most_in_flight, 1);
    Ok(())
}

#[test]
fn a_server_that_leaves_is_lost_with_no_call_in_flight() -> TestResult {
    let mut bench = Bench::new(Mode::LeaveAfterInitialized, like_main)?;
    assert_eq!(bench.next()?, Delivery::Ready);
    assert_eq!(bench.next()?, Delivery::Lost);
    assert!(bench.asked().is_empty(), "{:?}", bench.asked());
    Ok(())
}

#[test]
fn a_window_that_leaves_closes_the_server_input() -> TestResult {
    let Bench {
        link,
        stub,
        runtime: _runtime,
        ..
    } = Bench::ready(like_main)?;
    drop(link);
    stub.closed.recv_timeout(PATIENCE)?;
    Ok(())
}

#[test]
fn a_delivery_rings_once_it_can_be_read() -> TestResult {
    let mut bench = Bench::ready(like_main)?;
    // Les sonneries déjà reçues : celle de `Ready` a pu arriver après sa
    // lecture.
    while bench.rings.try_recv().is_ok() {}
    bench.link.send(Call::ListTools);
    bench.rings.recv_timeout(PATIENCE)?;
    assert_eq!(bench.link.try_recv(), Some(two_tools()));
    Ok(())
}
