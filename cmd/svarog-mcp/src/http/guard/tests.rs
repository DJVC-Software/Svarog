//! La porte sans entrée-sortie : la décision au démarrage, celle de chaque
//! requête, et les listes données à `rmcp`.
//!
//! Le nom de la variable, le chemin servi et les listes attendues sont
//! écrits ici en littéraux, jamais relus des constantes du module.

use super::*;

fn env(token: Option<&str>) -> BTreeMap<String, String> {
    token
        .map(|token| ("SVAROG_MCP_TOKEN".to_owned(), token.to_owned()))
        .into_iter()
        .collect()
}

fn addr(written: &str) -> SocketAddr {
    written
        .parse()
        .unwrap_or_else(|_| unreachable!("adresse d'épreuve : {written}"))
}

fn request(path: &str, authorization: Option<&str>) -> Request<()> {
    let mut request = Request::new(());
    *request.uri_mut() = path
        .parse()
        .unwrap_or_else(|_| unreachable!("chemin : {path}"));
    if let Some(value) = authorization {
        request.headers_mut().insert(
            AUTHORIZATION,
            HeaderValue::from_str(value).unwrap_or_else(|_| unreachable!("en-tête : {value}")),
        );
    }
    request
}

fn gate(address: &str, token: Option<&str>) -> Result<Gate, TokenRequired> {
    Gate::open(addr(address), &env(token))
}

#[test]
fn a_loopback_address_opens_without_a_token() {
    for address in ["127.0.0.1:7777", "127.0.0.2:0", "[::1]:7777"] {
        let opened = gate(address, None);
        assert!(opened.is_ok(), "{address}");
        assert!(opened.is_ok_and(|gate| !gate.requires_token()), "{address}");
    }
}

#[test]
fn a_non_loopback_address_without_a_token_is_refused() {
    for address in [
        "0.0.0.0:7777",
        "192.168.1.10:7777",
        "[::]:7777",
        "[::ffff:127.0.0.1]:7777",
    ] {
        let refused = gate(address, None).err().map(|error| error.addr);
        assert_eq!(refused, Some(addr(address)), "{address}");
    }
}

/// Le message nomme la variable à poser, et l'adresse refusée.
#[test]
fn the_refusal_names_the_variable_and_the_address() {
    let message = gate("0.0.0.0:7777", None)
        .err()
        .map(|error| error.to_string())
        .unwrap_or_default();
    assert!(message.contains("SVAROG_MCP_TOKEN"), "{message}");
    assert!(message.contains("0.0.0.0:7777"), "{message}");
}

#[test]
fn a_blank_token_counts_as_absent() {
    for blank in ["", "   ", "\t"] {
        assert!(gate("0.0.0.0:7777", Some(blank)).is_err(), "{blank:?}");
        assert!(
            gate("127.0.0.1:7777", Some(blank)).is_ok_and(|gate| !gate.requires_token()),
            "{blank:?}"
        );
    }
}

#[test]
fn a_non_loopback_address_with_a_token_opens_and_requires_it() {
    let opened = gate("0.0.0.0:7777", Some("jeton-d-epreuve"));
    assert!(opened.is_ok_and(|gate| gate.requires_token()));
}

/// Posé, le jeton est exigé sur la boucle locale aussi : une page web du
/// poste y est un client comme un autre.
#[test]
fn a_token_once_set_is_required_on_loopback_too() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", Some("jeton-d-epreuve"))?;
    assert_eq!(
        gate.admit(&mut request("/mcp", None)),
        Err(Refusal::Unauthorized)
    );
    Ok(())
}

#[test]
fn the_right_token_is_admitted_and_removed_from_the_request() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", Some("jeton-d-epreuve"))?;
    let mut admitted = request("/mcp", Some("Bearer jeton-d-epreuve"));
    assert_eq!(gate.admit(&mut admitted), Ok(()));
    assert!(admitted.headers().get("authorization").is_none());
    Ok(())
}

/// Le schéma se lit sans casse ; le jeton, lui, à l'octet.
#[test]
fn the_scheme_is_read_without_case_and_the_token_byte_for_byte() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", Some("jeton-d-epreuve"))?;
    assert_eq!(
        gate.admit(&mut request("/mcp", Some("bearer jeton-d-epreuve"))),
        Ok(())
    );
    for refused in [
        "Bearer JETON-D-EPREUVE",
        "Bearer jeton-d-epreuv",
        "Bearer jeton-d-epreuvee",
        "Bearer  jeton-d-epreuve",
        "Basic jeton-d-epreuve",
        "jeton-d-epreuve",
        "Bearer",
    ] {
        assert_eq!(
            gate.admit(&mut request("/mcp", Some(refused))),
            Err(Refusal::Unauthorized),
            "{refused}"
        );
    }
    Ok(())
}

/// Le jeton posé est lu sans les blancs qui l'entourent : un en-tête HTTP
/// les perd en route, et le jeton ne pourrait plus jamais être présenté.
#[test]
fn the_configured_token_is_read_without_surrounding_blanks() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", Some("  jeton-d-epreuve \n"))?;
    assert_eq!(
        gate.admit(&mut request("/mcp", Some("Bearer jeton-d-epreuve"))),
        Ok(())
    );
    Ok(())
}

/// Sans jeton exigé, un `Authorization` venu du client n'atteint pas plus
/// `rmcp`.
#[test]
fn without_a_token_an_authorization_is_dropped_all_the_same() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", None)?;
    let mut admitted = request("/mcp", Some("Bearer autre-chose"));
    assert_eq!(gate.admit(&mut admitted), Ok(()));
    assert!(admitted.headers().get("authorization").is_none());
    Ok(())
}

#[test]
fn only_the_endpoint_path_is_served() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", None)?;
    assert_eq!(gate.admit(&mut request("/mcp?x=1", None)), Ok(()));
    for path in ["/", "/autre", "/mcp/", "/mcp/autre", "/MCP"] {
        assert_eq!(
            gate.admit(&mut request(path, None)),
            Err(Refusal::NotFound),
            "{path}"
        );
    }
    Ok(())
}

/// Sans jeton, rien ne dit quels chemins existent.
#[test]
fn the_token_is_judged_before_the_path() -> Result<(), TokenRequired> {
    let gate = gate("127.0.0.1:7777", Some("jeton-d-epreuve"))?;
    assert_eq!(
        gate.admit(&mut request("/autre", None)),
        Err(Refusal::Unauthorized)
    );
    Ok(())
}

#[test]
fn origins_are_the_servers_own_at_the_bound_port() -> Result<(), TokenRequired> {
    let config = gate("127.0.0.1:0", None)?.config(addr("127.0.0.1:41234"));
    assert_eq!(
        config.allowed_origins,
        [
            "http://localhost:41234",
            "http://127.0.0.1:41234",
            "http://[::1]:41234",
        ]
    );
    Ok(())
}

/// Une autre adresse de la boucle locale que `127.0.0.1` : sans elle dans
/// les listes, `rmcp` refuserait le `Host` que tout client enverrait.
#[test]
fn another_loopback_address_joins_both_lists() -> Result<(), TokenRequired> {
    let config = gate("127.0.0.2:0", None)?.config(addr("127.0.0.2:5000"));
    assert_eq!(
        config.allowed_hosts,
        ["localhost", "127.0.0.1", "::1", "127.0.0.2"]
    );
    assert!(
        config
            .allowed_origins
            .contains(&"http://127.0.0.2:5000".to_owned()),
        "{:?}",
        config.allowed_origins
    );
    Ok(())
}

#[test]
fn a_local_gate_checks_host_against_loopback_names() -> Result<(), TokenRequired> {
    let config = gate("127.0.0.1:0", None)?.config(addr("127.0.0.1:41234"));
    assert_eq!(config.allowed_hosts, ["localhost", "127.0.0.1", "::1"]);
    Ok(())
}

/// Hors boucle locale, un client distant nomme le serveur comme il veut ;
/// le jeton garde, et l'adresse « toutes interfaces » n'est l'origine
/// d'aucune page.
#[test]
fn a_remote_gate_does_not_check_host() -> Result<(), TokenRequired> {
    let config = gate("0.0.0.0:0", Some("jeton-d-epreuve"))?.config(addr("0.0.0.0:41234"));
    assert!(
        config.allowed_hosts.is_empty(),
        "{:?}",
        config.allowed_hosts
    );
    assert_eq!(
        config.allowed_origins,
        [
            "http://localhost:41234",
            "http://127.0.0.1:41234",
            "http://[::1]:41234",
        ]
    );
    Ok(())
}

#[test]
fn an_unauthorized_refusal_asks_for_a_bearer_token() {
    let response = Refusal::Unauthorized.response();
    assert_eq!(response.status().as_u16(), 401);
    assert_eq!(
        response
            .headers()
            .get("www-authenticate")
            .and_then(|value| value.to_str().ok()),
        Some("Bearer")
    );
    let response = Refusal::NotFound.response();
    assert_eq!(response.status().as_u16(), 404);
    assert!(response.headers().get("www-authenticate").is_none());
}
