//! Le port, servi par une extension en mémoire : chaque méthode est un
//! outil `connector_*`, la clé part dans ses arguments, et ce que
//! l'extension rend entre dans Diffusion.

use std::error::Error as StdError;
use std::sync::Arc;
use std::sync::atomic::Ordering;

use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use tokio::runtime::{Builder, Runtime};

use crate::client::tests::stub::{Answers, Reply, Script};
use crate::connector::{Capability, Connector, Fault, Roster};
use crate::extension::outlet::{OUTLET_BOUNDS, Outlets, card};
use crate::extension::runner::BOUNDS;
use crate::extension::tests::memory::{Launches, Memory};
use crate::extension::{CAPABILITIES, Manifest};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le manifeste d'un connecteur d'épreuve qui sait lister et publier.
const MANIFEST: &str = r##"name = "carnet"
title = "Carnet"
version = "1"
command = ["carnet"]
provides = ["connector"]

[connector]
name = "Carnet"
glyph = "C"
color = "#3366cc"
key_page = "https://carnet.test/cles"
can = ["accounts", "publish", "post_figures"]

[connector.why]
account_figures = "Carnet ne compte pas les abonnés"
"##;

/// La réponse d'un outil qui rend `structured`.
fn answered(structured: &Value) -> Reply {
    Reply::Result(json!({
        "content": [{ "type": "text", "text": structured.to_string() }],
        "structuredContent": structured,
    }))
}

/// L'extension : un outil par méthode, ce qu'elle reçoit répété dans sa
/// réponse pour que l'épreuve le lise.
fn carnet(method: &str, params: &Value) -> Reply {
    if method != "tools/call" {
        return Reply::Result(json!({ "tools": [] }));
    }
    let arguments = &params["arguments"];
    let structured = match (params["name"].as_str(), arguments["key"].as_str()) {
        (_, Some("refusee")) => {
            return Reply::Result(json!({
                "content": [{ "type": "text", "text": "jeton inconnu" }],
                "structuredContent": { "fault": "key_refused" },
                "isError": true,
            }));
        }
        (Some("connector_roster"), Some(key)) => json!({
            "owner": format!("{key}@carnet.test"),
            "accounts": [{ "id": "carnet:ana", "name": "Ana", "network": "mastodon" }],
        }),
        (Some("connector_harvest"), _) => json!({ "posts": [{
            "account": "carnet:ana", "at": arguments["since"], "id": "p1",
            "text": "Bonjour", "media": "video", "figures": { "views": 12.0 },
        }]}),
        _ => return Reply::Error,
    };
    answered(&structured)
}

/// Le connecteur de `MANIFEST`, son extension répondant par `script`.
fn plugged(script: Script) -> Result<(Outlets, Launches, Runtime), Box<dyn StdError>> {
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let manifest = Manifest::parse(MANIFEST, "carnet")?;
    let socket = manifest.connector.ok_or("fiche absente")?;
    let launches = Launches::default();
    let start = Memory {
        runtime: runtime.handle().clone(),
        answers: Answers::Each(script),
        launches: launches.clone(),
    };
    let mut outlets = Outlets::default();
    outlets.add(card("carnet", &socket), start, BOUNDS);
    Ok((outlets, launches, runtime))
}

fn connector(outlets: &Outlets) -> Result<Arc<dyn Connector>, &'static str> {
    outlets.connectors().next().ok_or("aucun connecteur")
}

fn launched(launches: &Launches) -> usize {
    launches.count.load(Ordering::Acquire)
}

/// LE CRITÈRE : la fiche vient du manifeste, sous un identifiant qui ne
/// croise aucun connecteur natif, et rien n'est lancé pour la lire.
#[test]
fn the_card_comes_from_the_manifest_and_nothing_is_launched_to_read_it() -> TestResult {
    let (outlets, launches, _runtime) = plugged(carnet)?;
    let card = connector(&outlets)?.card();
    assert_eq!(
        (card.id.as_str(), card.name.as_str()),
        ("ext-carnet", "Carnet")
    );
    assert_eq!(card.glyph, ('C', [0x33, 0x66, 0xcc]));
    assert!(card.can(Capability::Publish) && !card.can(Capability::Delete));
    assert_eq!(
        card.lack(Capability::AccountFigures).as_deref(),
        Some("Carnet ne compte pas les abonnés")
    );
    assert_eq!(launched(&launches), 0);
    Ok(())
}

/// La mutation qu'il tue : une capacité du manifeste lue sous le nom
/// d'une autre, que l'ordre des deux listes ferait glisser.
#[test]
fn every_capability_of_the_manifest_is_read_as_itself() {
    let socket = crate::extension::Socket {
        name: "Tout".into(),
        glyph: 'T',
        color: [0, 0, 0],
        key_page: String::new(),
        key_hint: String::new(),
        can: CAPABILITIES.iter().map(|name| (*name).to_owned()).collect(),
        why: Vec::new(),
    };
    let read = card("tout", &socket).can;
    let names: Vec<&str> = read.iter().map(|capability| capability.name()).collect();
    assert_eq!(
        names,
        [
            "Comptes",
            "Publier",
            "Programmer",
            "État des posts",
            "Supprimer",
            "Chiffres des posts",
            "Chiffres des comptes"
        ]
    );
}

/// LE CRITÈRE : les comptes et les posts passent par les outils de
/// l'extension, la clé dans leurs arguments ; l'extension n'est lancée
/// qu'une fois pour tous.
///
/// Les mutations qu'il tue : la clé oubliée dans les arguments ; un
/// processus lancé à chaque appel ; une réponse lue sans ses défauts.
#[test]
fn accounts_and_posts_go_through_the_extension_with_the_key() -> TestResult {
    let (outlets, launches, runtime) = plugged(carnet)?;
    let connector = connector(&outlets)?;
    let key = SecretString::new("jeton-7");
    let (roster, posts) = runtime.block_on(async {
        let roster = connector.roster(&key).await?;
        let posts = connector.harvest(&key, &roster, 1_700_000_000).await?;
        Ok::<_, crate::connector::ConnectorError>((roster, posts))
    })?;
    assert_eq!(roster.owner.as_deref(), Some("jeton-7@carnet.test"));
    assert_eq!(roster.accounts[0].id, "carnet:ana");
    assert_eq!(posts[0].at, 1_700_000_000);
    assert!((posts[0].harvest.views - 12.0).abs() < f64::EPSILON);
    assert_eq!(posts[0].harvest.posts, 1);
    assert_eq!(launched(&launches), 1);
    let calls = launches.asked(0);
    let keys: Vec<&Value> = calls
        .iter()
        .filter(|(method, _)| method == "tools/call")
        .map(|(_, params)| &params["arguments"]["key"])
        .collect();
    assert_eq!(keys, [&json!("jeton-7"), &json!("jeton-7")]);
    Ok(())
}

/// LE CRITÈRE : une clé que le service refuse se dit « clé refusée »,
/// comme chez Buffer, et l'extension reste prête.
#[test]
fn a_refused_key_is_a_key_refusal_and_the_extension_keeps_serving() -> TestResult {
    let (outlets, launches, runtime) = plugged(carnet)?;
    let connector = connector(&outlets)?;
    let refused = runtime.block_on(connector.roster(&SecretString::new("refusee")));
    let fault = refused.err().map(|error| error.fault);
    assert_eq!(fault, Some(Fault::KeyRefused));
    let roster = runtime.block_on(connector.roster(&SecretString::new("bonne")))?;
    assert_eq!(roster.accounts.len(), 1);
    assert_eq!(launched(&launches), 1);
    Ok(())
}

/// LE CRITÈRE : Recharger relance l'extension au prochain appel.
///
/// La mutation qu'il tue : un Recharger qui garde l'ancien processus, et
/// l'ancien code.
#[test]
fn reload_launches_the_extension_again_on_the_next_call() -> TestResult {
    let (outlets, launches, runtime) = plugged(carnet)?;
    let connector = connector(&outlets)?;
    let key = SecretString::new("k");
    runtime.block_on(connector.roster(&key))?;
    outlets.reload();
    runtime.block_on(connector.roster(&key))?;
    assert_eq!(launched(&launches), 2);
    Ok(())
}

/// Une extension qui ne publie pas l'outil demandé le refuse, sans
/// tomber : son message se lit.
#[test]
fn a_missing_tool_is_refused_without_losing_the_extension() -> TestResult {
    let (outlets, launches, runtime) = plugged(carnet)?;
    let connector = connector(&outlets)?;
    let key = SecretString::new("k");
    let queued = runtime.block_on(connector.queue(&key, &Roster::default()));
    let fault = queued.err().map(|error| error.fault);
    assert!(matches!(fault, Some(Fault::Refused(_))), "{fault:?}");
    runtime.block_on(connector.roster(&key))?;
    assert_eq!(launched(&launches), 1);
    Ok(())
}

/// Une extension qui se tait passe la borne de l'appel : elle est tuée,
/// l'erreur la dit injoignable, et le prochain appel en relance une.
#[test]
fn a_silent_extension_is_unreachable_and_launched_again() -> TestResult {
    let silent: Script = |method, _| match method {
        "tools/call" => Reply::Silent,
        _ => Reply::Result(json!({ "tools": [] })),
    };
    let runtime = Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let launches = Launches::default();
    let start = Memory {
        runtime: runtime.handle().clone(),
        answers: Answers::Each(silent),
        launches: launches.clone(),
    };
    let socket = Manifest::parse(MANIFEST, "carnet")?
        .connector
        .ok_or("fiche")?;
    let short = crate::extension::runner::Bounds {
        call: std::time::Duration::from_millis(200),
        ..BOUNDS
    };
    let mut outlets = Outlets::default();
    outlets.add(card("carnet", &socket), start, short);
    let connector = connector(&outlets)?;
    let key = SecretString::new("k");
    let first = runtime.block_on(connector.roster(&key));
    let fault = first.err().map(|error| error.fault);
    assert!(
        matches!(&fault, Some(Fault::Unreachable(why)) if why.contains("plus de 0 s")),
        "{fault:?}"
    );
    let _again = runtime.block_on(connector.roster(&key));
    assert_eq!(launched(&launches), 2);
    Ok(())
}

/// Les bornes d'un connecteur : celles de l'ADR, l'appel raccourci.
#[test]
fn a_connector_call_is_bounded_shorter_than_a_montage_tool() {
    assert!(OUTLET_BOUNDS.call < BOUNDS.call);
    assert_eq!(OUTLET_BOUNDS.reply, BOUNDS.reply);
}
