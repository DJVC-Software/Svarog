//! La porte du serveur partagé devant la fenêtre (SV-240, ADR 0016) : le
//! serveur exige un jeton, la fenêtre en présente un mauvais, puis le bon ;
//! ou la fenêtre est jointe à un chemin que la porte ne sert pas.
//!
//! Le refus montré est jugé contre la réponse d'un `POST` nu, écrit à la
//! main sur la connexion avec le même jeton et au même chemin : rien de
//! `svarog-review` ni de reqwest n'y passe, et la porte juge le jeton et le
//! chemin avant de lire le corps.

use std::io::{Read, Write};
use std::net::{SocketAddr, TcpStream};

use serde_json::json;

use super::drawing;
use super::session::Session;
use super::shared::{Shared, TOOLS};
use super::{Bounded, Outcome, PATIENCE, Site, TestResult, montage};

/// Le jeton que la fenêtre présente à tort.
const WRONG: &str = "pas-le-bon";

/// Le statut et le corps de la réponse à un `POST` de `{}` sur `path`,
/// `token` présenté s'il est donné, la connexion fermée par le serveur
/// après sa réponse.
fn bare_post(address: SocketAddr, path: &str, token: Option<&str>) -> Outcome<(String, String)> {
    let mut stream = TcpStream::connect(address)?;
    stream.set_read_timeout(Some(PATIENCE))?;
    let authorization = token.map_or_else(String::new, |token| {
        format!("Authorization: Bearer {token}\r\n")
    });
    let request = format!(
        "POST {path} HTTP/1.1\r\nHost: {address}\r\n{authorization}\
         Accept: application/json, text/event-stream\r\nContent-Type: application/json\r\n\
         Content-Length: 2\r\nConnection: close\r\n\r\n{{}}"
    );
    stream.write_all(request.as_bytes())?;
    let mut response = Vec::new();
    stream.read_to_end(&mut response)?;
    let response = String::from_utf8(response)?;
    let (head, body) = response
        .split_once("\r\n\r\n")
        .ok_or_else(|| format!("réponse sans corps : {response}"))?;
    let status = head.split(' ').nth(1).ok_or("ligne de statut illisible")?;
    Ok((status.to_owned(), body.to_owned()))
}

/// Le critère : un mauvais jeton est refusé, et la fenêtre dit ce que la
/// porte écrit, son statut puis son corps, tels qu'un `POST` nu les reçoit,
/// et rien d'autre dans tout l'arbre : ni « Relire », que rien ne reprend,
/// ni constat. Le témoin : le bon jeton, sur le même serveur, attache, et
/// la fenêtre ouvre et lit le projet qu'on lui donne, le processus n'en
/// tenant aucun ; le journal compte cette seule ouverture, et aucune
/// fermeture : le projet reste ouvert, et une session de l'agent le lit.
///
/// Les mutations qu'elle tue : « Relire » montré sous le refus de la porte
/// (`crates/review/src/window.rs`) ; le jeton jamais présenté par
/// l'attache (`crates/review/src/client/http.rs`), et le bon n'attache
/// pas ; dans `crates/review/src/client/http/door.rs`, la porte jamais
/// relue, le refus rendu en serveur perdu, et le statut suivi de sa
/// raison, « 401 Unauthorized » ; dans `crates/review/src/client/shared.rs`,
/// `project_close` envoyé après la lecture qui a ouvert le projet donné.
#[test]
fn a_wrong_token_is_refused_word_for_word_and_the_right_one_attaches() -> TestResult {
    let site = Site::new("partage-jeton")?;
    if !montage::write(&site, "a_wrong_token_is_refused_word_for_word")? {
        return Ok(());
    }
    let token = format!("jeton-de-la-fenetre-{}", std::process::id());
    let shared = Shared::start(&site, &[("SVAROG_MCP_TOKEN", &token)])?;
    let runtime = Bounded::new()?;
    let mut refused = shared.window(&runtime, Some(WRONG), None)?;
    let (status, body) = bare_post(shared.address(), "/mcp", Some(WRONG))?;
    assert_eq!(status, "401");
    assert!(!body.is_empty(), "corps vide");
    refused.until_shown(&body)?;
    assert_eq!(drawing::said(&refused.harness), [status, body]);

    let mut admitted = shared.window(&runtime, Some(&token), Some(site.project()))?;
    admitted.until_shown("Voix")?;
    assert_eq!(shared.received(&TOOLS), [1, 0, 0, 0]);
    let url = format!("http://{}/mcp", shared.address());
    let page = Session::open(&url, Some(&token))?.done("timeline_inspect", &json!({}))?;
    assert!(page["clips"].is_array(), "{page}");
    Ok(())
}

/// Une adresse sans `/mcp` : la porte refuse par un `404`, et la fenêtre
/// dit ce qu'elle écrit, son statut puis son corps, tels qu'un `POST` nu
/// les reçoit au même chemin, et rien d'autre : ni « serveur perdu », que
/// le serveur n'est pas, ni « Relire ».
///
/// La mutation qu'elle tue, dans `crates/review/src/client/http/door.rs` :
/// seul le `401` d'`initialize` reposé à la porte, et la fenêtre dit
/// « serveur perdu ».
#[test]
fn an_address_without_mcp_shows_the_404_the_door_wrote() -> TestResult {
    let site = Site::new("partage-chemin")?;
    let shared = Shared::start(&site, &[])?;
    let runtime = Bounded::new()?;
    let mut refused = shared.window_at(&runtime, "/")?;
    let (status, body) = bare_post(shared.address(), "/", None)?;
    assert_eq!(status, "404");
    assert!(!body.is_empty(), "corps vide");
    refused.until_shown(&body)?;
    assert_eq!(drawing::said(&refused.harness), [status, body]);
    Ok(())
}
