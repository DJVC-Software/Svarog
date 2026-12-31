//! Recharger (SV-498) : le banc relance ses extensions, et chacune
//! reprend son code, donc ses outils.

use std::error::Error as StdError;
use std::sync::atomic::Ordering;

use serde_json::{Value, json};

use super::memory::Mounted;
use crate::client::tests::stub::Reply;
use crate::extension::Status;
use crate::extension::runner::BOUNDS;

type TestResult = Result<(), Box<dyn StdError>>;

/// L'extension avant qu'on change son code : un outil `old`.
fn before(method: &str, _params: &Value) -> Reply {
    tools(method, "old", "Avant")
}

/// La même, son code changé : un outil `new`.
fn after(method: &str, _params: &Value) -> Reply {
    tools(method, "new", "Après")
}

fn tools(method: &str, name: &str, title: &str) -> Reply {
    match method {
        "tools/list" => Reply::Result(json!({ "tools": [{
            "name": name,
            "title": title,
            "inputSchema": { "type": "object" },
        }]})),
        _ => Reply::Silent,
    }
}

/// LE CRITÈRE : une extension modifiée se recharge sans relancer la
/// fenêtre ; ses nouveaux outils remplacent les anciens.
///
/// Les mutations qu'il tue : un banc qui garderait l'ancienne tâche, et
/// ses outils d'avant ; un banc qui ajouterait la nouvelle à côté, et
/// montrerait l'extension deux fois.
#[test]
fn a_reloaded_extension_is_launched_again_with_its_new_tools() -> TestResult {
    let mut mounted = Mounted::new(before, BOUNDS)?;
    let standing = mounted.until(|standing| standing.status == Status::Ready)?;
    assert_eq!(standing.tools[0].title, "Avant");
    mounted.remount(after)?;
    let standing = mounted.until(|standing| {
        standing.status == Status::Ready && standing.tools.iter().any(|tool| tool.name == "new")
    })?;
    let titles: Vec<&str> = standing
        .tools
        .iter()
        .map(|tool| tool.title.as_str())
        .collect();
    assert_eq!(titles, ["Après"]);
    assert_eq!(mounted.bench.reports().len(), 1);
    assert_eq!(mounted.launches.count.load(Ordering::Acquire), 2);
    Ok(())
}
