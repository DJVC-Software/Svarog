//! La tâche d'une extension, menée contre le serveur bouchon du client
//! (`client/tests/stub.rs`) au bout d'un tube en mémoire (`memory.rs`).

use std::error::Error as StdError;
use std::sync::PoisonError;
use std::sync::atomic::Ordering;
use std::time::Duration;

use serde_json::{Value, json};

use super::memory::{Mounted, PATIENCE};
use crate::client::tests::stub::Reply;
use crate::extension::runner::{BOUNDS, Bounds};
use crate::extension::{Outcome, Status};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'extension du bouchon : un outil `marker`, qui répond ; `slow`, qui
/// ne répond jamais ; `huge`, qui répond trop.
fn marker(method: &str, params: &Value) -> Reply {
    match (method, params["name"].as_str()) {
        ("tools/list", _) => Reply::Result(json!({ "tools": [{
            "name": "marker",
            "title": "Poser un marqueur",
            "description": "Pose un marqueur à la tête de lecture.",
            "inputSchema": { "type": "object", "properties": { "label": { "type": "string" } } },
        }]})),
        ("tools/call", Some("marker")) => Reply::Result(json!({
            "content": [{ "type": "text", "text": "marqueur posé" }],
        })),
        ("tools/call", Some("huge")) => Reply::Result(json!({
            "content": [{ "type": "text", "text": "x".repeat(8_192) }],
        })),
        _ => Reply::Silent,
    }
}

/// Des bornes courtes : un appel d'un quart de seconde, une ligne de
/// 4 Kio.
const SHORT: Bounds = Bounds {
    start: Duration::from_secs(5),
    call: Duration::from_millis(250),
    reply: 4_096,
};

/// LE CRITÈRE : la fenêtre connaît une extension par `tools/list`.
#[test]
fn an_extension_is_known_by_its_tools_once_started() -> TestResult {
    let mounted = Mounted::new(marker, BOUNDS)?;
    let standing = mounted.until(|standing| standing.status == Status::Ready)?;
    let tools: Vec<_> = standing
        .tools
        .iter()
        .map(|tool| tool.title.as_str())
        .collect();
    assert_eq!(tools, ["Poser un marqueur"]);
    assert!(standing.tools[0].schema.contains_key("properties"));
    Ok(())
}

/// Un appel porte l'objet `svarog`, et rend le texte de l'outil.
#[test]
fn a_call_carries_the_svarog_object_and_returns_the_tool_text() -> TestResult {
    let mounted = Mounted::new(marker, BOUNDS)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    mounted.call("marker");
    let standing = mounted.until(|standing| standing.last.is_some())?;
    let answered = Outcome::Answered {
        text: "marqueur posé".into(),
        error: false,
    };
    assert_eq!(standing.last, Some(("marker".into(), answered)));
    let asked = mounted.launches.asked(0);
    let (_, params) = asked
        .iter()
        .find(|(method, _)| method == "tools/call")
        .ok_or("aucun tools/call")?;
    assert_eq!(
        params["arguments"]["svarog"],
        json!({
            "server": "http://127.0.0.1:7777/mcp",
            "token": "jeton-7",
            "project": "/films/essai.svarog",
            "playhead": "5/2",
            "selection": ["clip-7"],
        })
    );
    Ok(())
}

/// LE CRITÈRE : un appel dure au plus son délai ; passé, l'extension est
/// tuée et relancée, ses outils relus.
#[test]
fn a_call_past_its_deadline_times_out_and_the_extension_starts_again() -> TestResult {
    let mounted = Mounted::new(marker, SHORT)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    mounted.call("slow");
    let standing = mounted.until(|standing| standing.last.is_some())?;
    assert_eq!(standing.last, Some(("slow".into(), Outcome::TimedOut)));
    mounted.until(|standing| standing.status == Status::Ready)?;
    assert_eq!(mounted.launches.count.load(Ordering::Acquire), 2);
    Ok(())
}

/// LE CRITÈRE : un appel s'arrête sur demande, et le processus avec lui.
///
/// La mutation qu'il tue : l'arrêt qui n'annule que l'attente, et
/// l'extension qui travaille encore, le tube ouvert.
#[test]
fn a_stopped_call_closes_the_extension_and_starts_it_again() -> TestResult {
    let mounted = Mounted::new(marker, BOUNDS)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    mounted.call("slow");
    mounted.until(|standing| standing.status == Status::Calling("slow".into()))?;
    mounted.bench.stop_or_restart(0, false);
    let standing = mounted.until(|standing| standing.last.is_some())?;
    assert_eq!(standing.last, Some(("slow".into(), Outcome::Stopped)));
    let stubs = mounted
        .launches
        .stubs
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    stubs[0].closed.recv_timeout(PATIENCE)?;
    Ok(())
}

/// LE CRITÈRE : une réponse de plus que la borne est refusée.
#[test]
fn a_reply_over_the_limit_is_refused() -> TestResult {
    let mounted = Mounted::new(marker, SHORT)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    mounted.call("huge");
    let standing = mounted.until(|standing| standing.last.is_some())?;
    assert_eq!(standing.last, Some(("huge".into(), Outcome::TooLarge)));
    Ok(())
}

/// LE CRITÈRE : la fenêtre qui ferme son projet tue ses extensions.
///
/// La mutation qu'il tue : une tâche qui survit au banc, et une
/// extension qui tourne encore, projet fermé.
#[test]
fn dropping_the_bench_closes_the_extension() -> TestResult {
    let mounted = Mounted::new(marker, BOUNDS)?;
    mounted.until(|standing| standing.status == Status::Ready)?;
    let Mounted {
        bench,
        launches,
        runtime: _runtime,
    } = mounted;
    drop(bench);
    let stubs = launches
        .stubs
        .lock()
        .unwrap_or_else(PoisonError::into_inner);
    stubs[0].closed.recv_timeout(PATIENCE)?;
    Ok(())
}
