//! Ce que la porte du transport HTTP refuse à une requête, mesuré sur le
//! binaire : un jeton absent ou faux, une origine ou un hôte étrangers, la
//! requête préliminaire d'une page, un autre chemin que `/mcp`. Ce que le
//! démarrage refuse est dans `start.rs`.
//!
//! Chaque refus a son témoin : la même requête, ce qui est refusé en
//! moins, est servie. Sans lui, un serveur qui refuserait tout passerait
//! chaque épreuve.

use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};

use crate::client::{initialize, options, post};
use crate::served::{Served, site};
use crate::session::Session;
use crate::{Outcome, TestResult};

/// Un jeton d'épreuve, différent à chaque passe : le chercher dans le
/// journal ne peut pas tomber sur le reste d'une autre passe.
fn test_token() -> Outcome<String> {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH)?.as_nanos();
    Ok(format!("jeton-d-epreuve-{}-{nanos}", std::process::id()))
}

/// Une requête du protocole 2026-07-28 : sans session ni `initialize`,
/// servie d'emblée par `rmcp`.
fn stateless_call() -> Value {
    json!({
        "jsonrpc": "2.0", "id": 9, "method": "tools/call",
        "params": {
            "name": "timeline_inspect", "arguments": {},
            "_meta": {
                "io.modelcontextprotocol/protocolVersion": "2026-07-28",
                "io.modelcontextprotocol/clientCapabilities": {},
                "io.modelcontextprotocol/clientInfo": { "name": "epreuve", "version": "0" },
            },
        },
    })
}

const STATELESS_HEADERS: [(&str, &str); 3] = [
    ("mcp-protocol-version", "2026-07-28"),
    ("mcp-method", "tools/call"),
    ("mcp-name", "timeline_inspect"),
];

/// Posé, le jeton est exigé de chaque requête, sur la boucle locale aussi,
/// y compris de celle du protocole 2026-07-28 qu'aucune session ne porte ;
/// et il n'apparaît pas dans le journal, même en `trace`.
#[test]
fn with_a_token_set_every_request_must_carry_it_and_the_log_never_does() -> TestResult {
    let root = site("jeton")?;
    let token = test_token()?;
    let served = Served::start(
        &root,
        &[("SVAROG_MCP_TOKEN", &token), ("RUST_LOG", "trace")],
    )?;
    let url = served.url("/mcp");
    let bearer = format!("Bearer {token}");
    let good = [("authorization", bearer.as_str())];
    let wrong = [("authorization", "Bearer pas-le-bon")];

    assert_eq!(post(&url, &[], &initialize(1))?.status, 401);
    assert_eq!(post(&url, &wrong, &initialize(1))?.status, 401);
    assert_eq!(post(&url, &good, &initialize(1))?.status, 200);

    assert_eq!(
        post(&url, &STATELESS_HEADERS, &stateless_call())?.status,
        401
    );
    let with_token = [STATELESS_HEADERS.as_slice(), good.as_slice()].concat();
    let served_call = post(&url, &with_token, &stateless_call())?;
    assert_eq!(served_call.status, 200);
    assert!(served_call.message.is_some(), "aucune réponse JSON-RPC");

    let mut session = Session::open(&url, Some(&token))?;
    session.call("timeline_inspect", &json!({}))?;
    let log = served.log();
    assert!(log.len() > 5, "journal en trace : {} lignes", log.len());
    let leaks = log.iter().filter(|line| line.contains(&token)).count();
    assert_eq!(leaks, 0, "le jeton est dans {leaks} lignes du journal");
    Ok(())
}

/// Une page web du poste ne passe pas : son origine n'est pas celle du
/// serveur, qui n'en sert aucune ; un nom étranger dans `Host` (rebinding
/// DNS) non plus ; et seul `/mcp` est servi.
#[test]
fn a_foreign_origin_a_foreign_host_and_another_path_are_refused() -> TestResult {
    let root = site("origine")?;
    let served = Served::start(&root, &[])?;
    let url = served.url("/mcp");
    let port = served.address().port();
    let own = format!("http://127.0.0.1:{port}");
    let other_port = format!("http://127.0.0.1:{}", port ^ 1);
    let foreign_host = format!("evil.example:{port}");

    for origin in ["http://evil.example", "null", other_port.as_str()] {
        let reply = post(&url, &[("origin", origin)], &initialize(1))?;
        assert_eq!(reply.status, 403, "Origin: {origin}");
    }
    let reply = post(&url, &[("host", foreign_host.as_str())], &initialize(1))?;
    assert_eq!(reply.status, 403, "Host: {foreign_host}");
    assert_eq!(
        post(&served.url("/autre"), &[], &initialize(1))?.status,
        404
    );

    assert_eq!(post(&url, &[], &initialize(1))?.status, 200);
    assert_eq!(
        post(&url, &[("origin", own.as_str())], &initialize(1))?.status,
        200
    );
    let localhost = format!("localhost:{port}");
    assert_eq!(
        post(&url, &[("host", localhost.as_str())], &initialize(1))?.status,
        200
    );
    Ok(())
}

/// La requête préliminaire qu'une page envoie avant un `POST` d'une autre
/// origine porte son `Origin`, et `rmcp` juge l'origine avant la méthode :
/// elle reçoit `403`. Le témoin, le même `OPTIONS` sans origine, reçoit le
/// `405` d'une méthode que le service ne sert pas.
#[test]
fn a_preflight_from_a_foreign_page_is_refused_on_its_origin() -> TestResult {
    let root = site("preliminaire")?;
    let served = Served::start(&root, &[])?;
    let url = served.url("/mcp");
    let preflight = [
        ("origin", "http://evil.example"),
        ("access-control-request-method", "POST"),
        (
            "access-control-request-headers",
            "content-type, mcp-session-id",
        ),
    ];
    assert_eq!(options(&url, &preflight)?, 403, "préliminaire étranger");
    assert_eq!(options(&url, &preflight[1..])?, 405, "OPTIONS sans origine");
    Ok(())
}
