//! Le téléchargement du catalogue et de ses archives, en https.
//!
//! **Chaque requête a son fil et son exécuteur** : l'installation tourne
//! dans un fil de Réglages, et la ligne de commande dans l'exécuteur de
//! `svarog-mcp`, où un exécuteur de plus ne se lance pas. Un client neuf
//! par requête, parce que ses connexions gardées appartiennent à
//! l'exécuteur qui les a ouvertes.
//!
//! **Seul https passe**, sauf `http://` vers le poste lui-même : c'est ce
//! que sert le serveur local des épreuves, et rien d'autre ne l'atteint.
//! Un renvoi est suivi cinq fois au plus, et seulement vers https : les
//! archives d'une version GitHub se servent d'un autre hôte.
//!
//! **Aucune erreur ne porte d'URL** (`reqwest::Error::without_url`), comme
//! pour les réseaux (`web.rs`).

use std::net::IpAddr;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, Url};
use rustls_platform_verifier::BuilderVerifierExt;

use super::error::PackageError;

/// Ce qu'une requête attend sa réponse entière.
const TIMEOUT: Duration = Duration::from_secs(120);
/// Ce qu'une requête attend la connexion.
const CONNECT: Duration = Duration::from_secs(10);
/// Les renvois suivis au plus.
const REDIRECTS: usize = 5;

/// `text` si le catalogue peut le lire : https, ou http vers le poste.
pub(crate) fn allowed(text: &str) -> Result<Url, PackageError> {
    let refused = || PackageError::Address(text.to_owned());
    let url = Url::parse(text).map_err(|_| refused())?;
    let host = url.host_str().unwrap_or_default();
    let local = host == "localhost"
        || host
            .trim_matches(['[', ']'])
            .parse::<IpAddr>()
            .is_ok_and(|ip| ip.is_loopback());
    match url.scheme() {
        "https" if !host.is_empty() => Ok(url),
        "http" if local => Ok(url),
        _ => Err(refused()),
    }
}

/// Le corps de `url`, lu jusqu'à `limit` octets plus un : l'appelant
/// sait ainsi qu'il est plus long, sans l'avoir lu en entier.
///
/// # Errors
///
/// [`PackageError::Address`] pour une adresse refusée,
/// [`PackageError::Unreachable`] sans réponse, [`PackageError::Status`]
/// pour un refus du serveur.
pub(crate) fn download(url: &str, limit: u64) -> Result<Vec<u8>, PackageError> {
    let url = allowed(url)?;
    thread::spawn(move || {
        let runtime = tokio::runtime::Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| PackageError::Unreachable(error.to_string()))?;
        runtime.block_on(fetch(url, limit))
    })
    .join()
    .unwrap_or_else(|_| {
        Err(PackageError::Unreachable(
            "téléchargement interrompu".into(),
        ))
    })
}

fn unreachable(error: reqwest::Error) -> PackageError {
    PackageError::Unreachable(error.without_url().to_string())
}

/// Le corps de `url`, au plus `limit` plus un octets.
async fn fetch(url: Url, limit: u64) -> Result<Vec<u8>, PackageError> {
    let mut response = client()?.get(url).send().await.map_err(unreachable)?;
    let status = response.status();
    if !status.is_success() {
        return Err(PackageError::Status(status.as_u16()));
    }
    let bound = usize::try_from(limit.saturating_add(1)).unwrap_or(usize::MAX);
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(unreachable)? {
        let room = bound.saturating_sub(body.len());
        body.extend_from_slice(&chunk[..chunk.len().min(room)]);
        if body.len() >= bound {
            break;
        }
    }
    Ok(body)
}

/// Un client https : `ring`, les versions sûres, les racines du poste,
/// comme celui des réseaux (`buffer/https.rs`), mais qui suit les renvois
/// vers https.
fn client() -> Result<Client, PackageError> {
    let unready = |why: String| PackageError::Unreachable(why);
    let crypto = Arc::new(rustls::crypto::ring::default_provider());
    let tls = rustls::ClientConfig::builder_with_provider(crypto)
        .with_safe_default_protocol_versions()
        .and_then(BuilderVerifierExt::with_platform_verifier)
        .map_err(|error| unready(format!("pile TLS : {error}")))?
        .with_no_client_auth();
    Client::builder()
        .tls_backend_preconfigured(tls)
        .redirect(Policy::custom(follow))
        .connect_timeout(CONNECT)
        .timeout(TIMEOUT)
        .user_agent("svarog-review")
        .build()
        .map_err(|error| unready(format!("client HTTP : {error}")))
}

/// Un renvoi suivi s'il mène en https, dans la borne.
fn follow(attempt: Attempt<'_>) -> reqwest::redirect::Action {
    if attempt.previous().len() > REDIRECTS {
        attempt.error("trop de renvois")
    } else if attempt.url().scheme() == "https" {
        attempt.follow()
    } else {
        attempt.stop()
    }
}

#[cfg(test)]
mod tests {
    use super::allowed;

    #[test]
    fn only_https_or_the_local_machine_is_read() {
        assert!(allowed("https://github.com/a/b.tar.gz").is_ok());
        assert!(allowed("http://127.0.0.1:8080/index.json").is_ok());
        assert!(allowed("http://localhost/index.json").is_ok());
        assert!(allowed("http://[::1]:9/index.json").is_ok());
        assert!(allowed("http://example.com/index.json").is_err());
        assert!(allowed("file:///etc/passwd").is_err());
        assert!(allowed("ftp://example.com/a").is_err());
        assert!(allowed("pas une adresse").is_err());
    }
}
