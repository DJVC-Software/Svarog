//! L'image du moniteur en attache enfant (`client/frame.rs`, SV-357) :
//! le projet ouvert autour de `preview`, puis refermé, et la réponse
//! rendue au moniteur, jamais au bureau.

use serde_json::{Value, json};
use svarog_timeline::Timecode;

use super::bench::{Bench, TestResult, like_main};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Said};

/// Une ouverture qui ne se lit pas referme le projet, et rend au moniteur
/// le constat d'une réponse illisible (SV-358). Rendue comme une réponse
/// du bureau, elle laissait le moniteur en vol à jamais, chaque visée
/// suivante retenue, et le bureau l'aurait prise pour la réponse de
/// l'appel qu'il attend.
///
/// La mutation qu'il tue, dans `client/frame.rs` : l'ouverture illisible
/// rendue par `read::abandon`, comme une lecture.
#[test]
fn an_image_whose_opening_does_not_read_closes_and_answers_the_monitor() -> TestResult {
    fn unreadable(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("project_open") => Reply::Result(json!({ "isError": false })),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(unreadable)?;
    let delivered = bench.ask(Call::Frame(Timecode::ZERO, None))?;
    assert_eq!(delivered, Delivery::Framed(Err(Said::Unexpected)));
    assert_eq!(bench.asked(), ["project_open", "project_close"]);
    Ok(())
}
