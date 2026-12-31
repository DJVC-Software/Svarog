//! La lecture sur le serveur partagé (`client/shared.rs`,
//! `client/current.rs`) : l'abonnement à la ressource du projet que le
//! processus tient, puis sa lecture, d'une seule requête, sans rien ouvrir
//! ni fermer ; `no_project` montré mot pour mot, ou le projet donné ouvert,
//! à l'attache seulement ; un projet ouvert par un autre entre-temps lu
//! quand même.
//!
//! La scène attendue est assemblée de la page et du catalogue du même
//! projet, au rang d'historique de la ressource (`bench::shared_read`),
//! sans le décodeur de la ressource.

use serde_json::{Value, json};

use super::{already_open, moved_state, no_project_refusal, opened_by, shared_scene, unopened};
use crate::client::tests::bench::{
    Bench, TestResult, current, like_main, outcome, path, shared_read,
};
use crate::client::tests::stub::{Answers, Reply};
use crate::client::tests::writing::{moved, page};
use crate::domain::{Call, Delivery, Refusal};

/// L'adresse que nomme chaque requête `method` que la fenêtre a envoyée.
pub(super) fn uris(bench: &Bench, method: &str) -> Vec<Value> {
    let record = bench.stub.record();
    let sent = record.requests.iter();
    let sent = sent.filter(|(name, _)| name == method);
    sent.map(|(_, params)| params["uri"].clone()).collect()
}

/// Le processus tient le projet de test : la fenêtre s'abonne à la
/// ressource du projet, puis la lit, d'une seule requête ; rien d'autre ne
/// part, ni page, ni le `project_open` du projet donné à l'attache.
///
/// Les mutations qu'il tue, dans `client/shared.rs` et
/// `client/tenure.rs` : la lecture partagée faite de pages de
/// `timeline_inspect` et de `media_list`, que l'agent périme en écrivant
/// entre deux ; menée comme celle de l'attache enfant, qui ouvre puis ferme
/// le projet de l'agent ; le projet donné ouvert avant toute lecture. Et
/// dans `client/shared.rs` et `client/current.rs` (SV-276) : l'abonnement
/// retiré ; parti après la lecture, qui laisserait sans notification une
/// écriture tombée entre les deux ; fait à une autre adresse.
#[test]
fn a_shared_read_subscribes_then_reads_the_resource_once_opening_nothing() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(like_main), Some(path()?))?;
    assert_eq!(bench.ask(Call::Read)?, shared_read()?);
    assert_eq!(bench.asked(), ["resources/subscribe", "resources/read"]);
    let project = [json!("svarog://project/current")];
    assert_eq!(uris(&bench, "resources/subscribe"), project);
    assert_eq!(uris(&bench, "resources/read"), project);
    Ok(())
}

/// Aucun projet ouvert, aucun projet donné : le refus que l'erreur du
/// serveur porte se montre tel qu'il l'écrit, et rien d'autre ne part.
///
/// La mutation qu'il tue, dans `client/current.rs` : l'erreur lue sans
/// son `data`, et `no_project` rendu en réponse inattendue.
#[test]
fn no_project_open_and_none_given_shows_no_project_word_for_word() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(unopened), None)?;
    let refused = Delivery::Refused(no_project_refusal());
    assert_eq!(bench.ask(Call::Read)?, refused);
    assert_eq!(bench.asked(), ["resources/subscribe", "resources/read"]);
    Ok(())
}

/// Aucun projet ouvert : le projet donné l'est, puis lu, et le nom que
/// l'ouverture rend est celui de la fenêtre.
///
/// Les mutations qu'il tue : `no_project` montré malgré le projet donné ;
/// le nom de l'ouverture perdu.
#[test]
fn a_given_project_is_opened_when_the_process_holds_none() -> TestResult {
    fn named(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let open = outcome(&json!({ "name": "Vidéo de test" }), false);
        opened_by(open, method, params, seen)
    }
    let mut bench = Bench::shared(Answers::Seeing(named), Some(path()?))?;
    let expected = Delivery::Read {
        name: Some("Vidéo de test".to_owned()),
        scene: shared_scene(page(|_| {})?)?,
    };
    assert_eq!(bench.ask(Call::Read)?, expected);
    let asked = [
        "resources/subscribe",
        "resources/read",
        "project_open",
        "resources/read",
    ];
    assert_eq!(bench.asked(), asked);
    let path = path()?;
    let opened = [json!({ "path": path.as_str() })];
    assert_eq!(bench.arguments("project_open"), opened);
    Ok(())
}

/// L'agent a fermé le projet pour en ouvrir un autre : la relecture que la
/// fenêtre demande montre `no_project` mot pour mot, et n'ouvre pas le
/// projet donné à l'attache, qui prendrait la place de celui de l'agent.
///
/// La mutation qu'il tue, dans `client/tenure.rs` : la relecture menée
/// comme la lecture de l'attache, qui rouvre le projet donné à chaque
/// clic sur « Relire ».
#[test]
fn a_reread_never_opens_the_given_project() -> TestResult {
    let mut bench = Bench::shared(Answers::Each(unopened), Some(path()?))?;
    let refused = Delivery::Refused(no_project_refusal());
    assert_eq!(bench.ask(Call::Reread)?, refused);
    assert_eq!(bench.asked(), ["resources/read"]);
    Ok(())
}

/// Un projet ouvert par un autre entre la lecture refusée et l'ouverture :
/// `already_open` dit que le processus en tient un, et c'est lui qui est
/// lu.
///
/// La mutation qu'elle tue : ce refus montré comme celui d'une ouverture
/// qui n'a pas pu se faire.
#[test]
fn a_project_opened_in_between_is_read_anyway() -> TestResult {
    fn raced(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        opened_by(outcome(&already_open(), true), method, params, seen)
    }
    let mut bench = Bench::shared(Answers::Seeing(raced), Some(path()?))?;
    assert_eq!(bench.ask(Call::Read)?, shared_read()?);
    let asked = [
        "resources/subscribe",
        "resources/read",
        "project_open",
        "resources/read",
    ];
    assert_eq!(bench.asked(), asked);
    Ok(())
}

/// Une ouverture refusée pour une autre raison : le refus se montre, et
/// rien n'est lu ni fermé.
///
/// La mutation qu'il tue : tout refus de l'ouverture pris pour
/// `already_open`, et la ressource relue.
#[test]
fn an_open_refused_otherwise_is_shown_and_nothing_is_read_or_closed() -> TestResult {
    fn locked(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let refusal = json!({
            "code": "locked",
            "details": { "by_pid": "10964", "since": "1790718498" },
            "message": "projet déjà ouvert par le processus 10964 depuis 1790718498",
        });
        opened_by(outcome(&refusal, true), method, params, seen)
    }
    let mut bench = Bench::shared(Answers::Seeing(locked), Some(path()?))?;
    let refusal = Refusal {
        code: "locked".to_owned(),
        message: "projet déjà ouvert par le processus 10964 depuis 1790718498".to_owned(),
    };
    assert_eq!(bench.ask(Call::Read)?, Delivery::Refused(refusal));
    assert_eq!(
        bench.asked(),
        ["resources/subscribe", "resources/read", "project_open"]
    );
    Ok(())
}

/// Illisible, la réponse de `project_open` ne dit pas si le projet est
/// ouvert ; il n'est pas refermé pour autant : la fermeture fermerait le
/// projet du processus, quel que soit celui qui l'a ouvert.
///
/// La mutation qu'il tue : l'ouverture illisible refermée, comme en
/// attache enfant.
#[test]
fn an_open_whose_answer_does_not_read_is_not_closed() -> TestResult {
    fn nameless(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        opened_by(outcome(&json!({ "name": 3 }), false), method, params, seen)
    }
    let mut bench = Bench::shared(Answers::Seeing(nameless), Some(path()?))?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    assert_eq!(
        bench.asked(),
        ["resources/subscribe", "resources/read", "project_open"]
    );
    Ok(())
}

/// Une ressource qui ne se lit pas, un fondu d'une forme que le domaine ne
/// connaît pas : la lecture s'arrête là, sans ouvrir le projet donné ni
/// rien fermer.
///
/// La mutation qu'elle tue : le projet donné ouvert après toute lecture en
/// échec, et non sur `no_project` seul.
#[test]
fn a_resource_that_does_not_read_opens_nothing_and_closes_nothing() -> TestResult {
    fn wipe(method: &str, params: &Value) -> Reply {
        match method {
            "resources/read" => current(|state| {
                let fades = &mut state["timeline"]["tracks"][0]["transitions"];
                fades["3/1"]["kind"] = json!("Wipe");
            }),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::shared(Answers::Each(wipe), Some(path()?))?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    assert_eq!(bench.asked(), ["resources/subscribe", "resources/read"]);
    Ok(())
}

/// Une erreur qui ne porte aucun refus — le verrou du projet empoisonné,
/// `-32603` sans `data` — est une réponse qui ne se lit pas, et n'ouvre
/// pas le projet donné.
///
/// La mutation qu'elle tue, dans `client/current.rs` : toute erreur du
/// protocole montrée comme un refus, de son code et de son message.
#[test]
fn an_error_that_carries_no_refusal_does_not_read() -> TestResult {
    fn poisoned(method: &str, params: &Value) -> Reply {
        match method {
            "resources/read" => Reply::Rejected(json!({
                "code": -32603,
                "message": "verrou du projet empoisonné",
            })),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::shared(Answers::Each(poisoned), Some(path()?))?;
    assert_eq!(bench.ask(Call::Read)?, Delivery::Unexpected);
    assert_eq!(bench.asked(), ["resources/subscribe", "resources/read"]);
    Ok(())
}

/// Deux relectures, deux lectures de la ressource : la seconde montre ce
/// que l'agent a écrit entre les deux. Le client de rmcp garde une
/// ressource le temps que son `ttlMs` lui accorde, et le serveur n'en écrit
/// pas ; aucune lecture n'est servie d'un cache.
///
/// La mutation qu'il tue, dans `client.rs` : le cache du client de rmcp
/// réglé à garder une réponse qui ne dit pas combien de temps.
#[test]
fn each_reread_reads_the_resource_again() -> TestResult {
    fn written(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
        let read = seen.iter().any(|(method, _)| method == "resources/read");
        match method {
            "resources/read" if read => current(moved_state),
            _ => like_main(method, params),
        }
    }
    let mut bench = Bench::shared(Answers::Seeing(written), None)?;
    assert_eq!(bench.ask(Call::Reread)?, shared_read()?);
    let expected = Delivery::Read {
        name: None,
        scene: shared_scene(page(moved)?)?,
    };
    assert_eq!(bench.ask(Call::Reread)?, expected);
    assert_eq!(bench.asked(), ["resources/read", "resources/read"]);
    Ok(())
}
