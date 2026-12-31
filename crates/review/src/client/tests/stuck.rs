//! Un serveur qui tient le verrou sans avancer : il cesse de répondre, ou
//! rend sans fin le même curseur. Ni l'un ni l'autre ne garde la lecture,
//! et le verrou avec elle, au-delà d'une borne.

use std::time::Instant;

use serde_json::Value;

use super::bench::{ANSWER, Bench, PATIENCE, TEST_100, TestResult, like_main, recorded};
use super::stub::Reply;
use crate::domain::{Call, Delivery};

/// Le serveur répond à `project_open`, puis plus rien, sans mourir : la
/// lecture rend `Lost` au bout du délai de l'attache, et la fenêtre lâche
/// le service, donc l'entrée du serveur — celle qu'un enfant lit comme la
/// fin de sa session, avant que rmcp ne le tue.
///
/// Les mutations qu'il tue, dans `client.rs` : aucun délai, et l'épreuve
/// tombe sur le sien, dix secondes ; la perte remise mais la file gardée,
/// et l'entrée du serveur reste ouverte.
#[test]
fn a_server_silent_in_the_middle_of_a_read_is_lost_and_let_go() -> TestResult {
    fn silent(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => Reply::Silent,
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(silent)?;
    let asked = Instant::now();
    assert_eq!(bench.ask(Call::Read)?, Delivery::Lost);
    let waited = asked.elapsed();
    assert!(waited >= ANSWER, "perdu après {waited:?}");
    bench.stub.closed.recv_timeout(PATIENCE)?;
    assert_eq!(bench.asked(), ["project_open", "timeline_inspect"]);
    Ok(())
}

/// Chaque page du serveur rend le curseur `"x"`, qu'elle l'ait reçu ou
/// non : la deuxième page rend un curseur déjà suivi, la lecture ne se lit
/// pas, et le projet est fermé.
///
/// La mutation qu'il tue, dans `client/read.rs` : le curseur suivi sans
/// vérifier qu'il avance, et la lecture tourne, verrou tenu, jusqu'au
/// délai de l'attache, qui rend `Lost`.
#[test]
fn a_cursor_already_followed_ends_the_read_and_closes_the_project() -> TestResult {
    fn stuck(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => {
                let Reply::Result(mut result) = recorded(TEST_100) else {
                    return Reply::Error;
                };
                result["structuredContent"]["next_cursor"] = Value::from("x");
                Reply::Result(result)
            }
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(stuck)?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    let session = [
        "project_open",
        "timeline_inspect",
        "timeline_inspect",
        "project_close",
    ];
    assert_eq!(bench.asked(), session);
    Ok(())
}
