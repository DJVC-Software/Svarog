//! Un fichier du poste joint à un post Mastodon : `POST /api/v2/media`
//! en `multipart/form-data`, puis, si l'instance le traite encore (202),
//! `GET /api/v1/media/:id` jusqu'à ce qu'elle rende 200, son traitement
//! fini (206 tant qu'il dure). Un post qui joint un média pas encore
//! traité est refusé par l'instance.

use std::path::Path;
use std::time::Duration;

use reqwest::Method;

use super::api::{Api, Ask};
use super::key::Login;
use super::wire::Attachment;
use crate::connector::Fault;
use crate::web::mime_of;

/// Les relectures d'un média en traitement, au plus.
const TRIES: usize = 60;

/// L'identifiant du média `file` déposé sur l'instance, son traitement
/// fini, relu toutes les `pause`.
pub(super) async fn attach(
    api: &Api,
    login: &Login,
    file: &Path,
    pause: Duration,
) -> Result<String, Fault> {
    let name = file.file_name().map_or_else(
        || "fichier".to_owned(),
        |name| name.to_string_lossy().into_owned(),
    );
    let bytes = tokio::fs::read(file)
        .await
        .map_err(|error| Fault::Refused(format!("{name} : {error}")))?;
    let body = multipart(&name, mime_of(file), &bytes)?;
    let ask = Ask {
        method: Method::POST,
        path: "/api/v2/media",
        body: Some(body),
    };
    let (status, made): (u16, Attachment) = api.call(login, ask).await?;
    if status == 202 {
        wait(api, login, &made.id, pause).await?;
    }
    Ok(made.id)
}

/// Attend que le média `id` soit traité.
async fn wait(api: &Api, login: &Login, id: &str, pause: Duration) -> Result<(), Fault> {
    let path = format!("/api/v1/media/{id}");
    for _ in 0..TRIES {
        tokio::time::sleep(pause).await;
        let (status, _): (u16, Attachment) = api.call(login, Ask::get(&path)).await?;
        if status == 200 {
            return Ok(());
        }
    }
    Err(Fault::Refused(
        "l'instance n'a pas fini de traiter le média".into(),
    ))
}

/// Le corps `multipart/form-data` d'un seul champ `file`, et son type.
fn multipart(name: &str, mime: &str, bytes: &[u8]) -> Result<(Vec<u8>, String), Fault> {
    let mut random = [0_u8; 16];
    getrandom::fill(&mut random).map_err(|error| Fault::Unreachable(error.to_string()))?;
    let boundary = random
        .iter()
        .fold(String::new(), |hex, byte| hex + &format!("{byte:02x}"));
    let boundary = format!("svarog-{boundary}");
    // Un nom de fichier ne casse pas l'en-tête de sa partie.
    let name: String = name
        .chars()
        .filter(|c| *c != '"' && !c.is_control())
        .collect();
    let mut body = format!(
        "--{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"{name}\"\r\nContent-Type: {mime}\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(bytes);
    body.extend_from_slice(format!("\r\n--{boundary}--\r\n").as_bytes());
    Ok((body, format!("multipart/form-data; boundary={boundary}")))
}
