//! Une page plus lourde que les 64 Kio d'une réponse (`client/read.rs`) :
//! redemandée deux fois plus courte, au même curseur, jusqu'à une entrée.

use serde_json::{Value, json};

use super::bench::{Bench, TestResult, like_main, outcome, test_read};
use super::reading::{SECOND, THIRD, no_project, test_2};
use super::stub::Reply;
use crate::domain::{Call, Delivery, Refusal};

/// `response_too_large`, dans la forme que `timeline_inspect` l'écrit.
fn too_large_refusal() -> Value {
    json!({
        "code": "response_too_large",
        "details": { "bytes": 70000, "maximum": 65536 },
        "message": "réponse de 70000 octets, au-delà des 65536 admis",
    })
}

/// `timeline_inspect { limit, cursor }`, le curseur s'il y en a un.
fn inspect(limit: u32, cursor: Option<&str>) -> Value {
    match cursor {
        Some(cursor) => json!({ "limit": limit, "cursor": cursor }),
        None => json!({ "limit": limit }),
    }
}

/// Le projet de test, dont chaque page pèse trop au-delà de trois entrées :
/// la page de cent, puis celles de cinquante, vingt-cinq, douze et six
/// sont refusées ; celle de trois passe, et les suivantes, au même
/// `limit`, aussi.
///
/// Les mutations qu'il tue, dans `client/read.rs` : le refus montré sans
/// redemander ; la page redemandée au même `limit`, qui tourne jusqu'au
/// délai de l'attache ; la page redemandée sans son curseur ; le `limit`
/// revenu à cent à la page suivante, refusé de nouveau.
#[test]
fn a_page_too_large_is_asked_again_half_as_long_until_it_fits() -> TestResult {
    fn heavy(method: &str, params: &Value) -> Reply {
        let arguments = &params["arguments"];
        match params["name"].as_str() {
            Some("timeline_inspect") if arguments["limit"].as_u64() > Some(3) => {
                outcome(&too_large_refusal(), true)
            }
            Some("timeline_inspect") => test_2(arguments["cursor"].as_str()),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(heavy)?;
    assert_eq!(bench.ask(Call::Read)?, test_read()?);
    let pages = [
        inspect(100, None),
        inspect(50, None),
        inspect(25, None),
        inspect(12, None),
        inspect(6, None),
        inspect(3, None),
        inspect(3, SECOND),
        inspect(3, THIRD),
    ];
    assert_eq!(bench.arguments("timeline_inspect"), pages);
    assert_eq!(
        bench.arguments("media_list"),
        [json!({ "limit": 100, "nested_content": true })]
    );
    Ok(())
}

/// Une page trop lourde même d'une seule entrée — un résumé de mille
/// pistes —, et `project_close` répond par un autre refus : sept pages
/// demandées, de cent à une entrée, puis c'est le refus de la page qui se
/// montre, et le verrou est rendu.
///
/// Les mutations qu'il tue : la page redemandée sans fin ; la lecture
/// arrêtée sans `project_close` ; le refus de la fermeture montré à la
/// place de celui de la page.
#[test]
fn a_page_too_large_even_alone_closes_the_project_and_shows_that_refusal() -> TestResult {
    fn too_large(method: &str, params: &Value) -> Reply {
        match params["name"].as_str() {
            Some("timeline_inspect") => outcome(&too_large_refusal(), true),
            Some("project_close") => outcome(&no_project(), true),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::ready(too_large)?;
    let refusal = Refusal {
        code: "response_too_large".to_owned(),
        message: "réponse de 70000 octets, au-delà des 65536 admis".to_owned(),
    };
    assert_eq!(bench.ask(Call::Read)?, Delivery::Refused(refusal));
    let limits: Vec<Value> = [100, 50, 25, 12, 6, 3, 1]
        .map(|limit| inspect(limit, None))
        .to_vec();
    assert_eq!(bench.arguments("timeline_inspect"), limits);
    let session: Vec<&str> = ["project_open"]
        .into_iter()
        .chain(["timeline_inspect"; 7])
        .chain(["project_close"])
        .collect();
    assert_eq!(bench.asked(), session);
    Ok(())
}
