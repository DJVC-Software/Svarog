//! Ce que le service et le réseau répondent, traduit vers [`Error`]
//! (docs/INGENIERIE.md § 2.4).
//!
//! Un refus porte un message dans la forme que le service documente :
//! c'est [`Service::detail`] qui l'en extrait, et sans lui les premiers
//! caractères du corps suffisent. Une clé refusée (401, 403) ne porte
//! rien : le statut dit tout, et rien de la réponse ne doit rejoindre le
//! journal. Un échec du réseau est décrit par reqwest avec l'URL
//! demandée : son chemin dit où ça a cassé et reste, sa requête — la clé,
//! pour un service qui la lit là — est retirée avant.

use std::error::Error as StdError;
use std::io::{self, Read};
use std::time::Duration;

use reqwest::StatusCode;
use reqwest::blocking::Response;

use crate::error::Error;

use super::Service;

/// Le statut sur lequel on réessaie.
pub(super) const TOO_MANY_REQUESTS: u16 = 429;
/// Octets lus d'un corps d'erreur : de quoi trouver le message.
const ERROR_BODY_BYTES: u64 = 64 * 1024;
/// Caractères du corps gardés quand il n'a pas la forme documentée.
const DETAIL_CHARS: usize = 200;

/// Rend la réponse si elle est acceptée, l'erreur qu'elle décrit sinon.
///
/// # Errors
///
/// [`Error::Unauthorized`] pour 401 et 403 ; [`Error::ServiceRefused`]
/// pour tout autre statut hors 2xx, avec le message du service.
pub(super) fn accept(service: &Service, mut response: Response) -> Result<Response, Error> {
    let code = response.status();
    if code.is_success() {
        return Ok(response);
    }
    if code == StatusCode::UNAUTHORIZED || code == StatusCode::FORBIDDEN {
        return Err(Error::Unauthorized {
            provider: service.provider.clone(),
        });
    }
    let mut body = Vec::new();
    // Le corps n'est lu que pour son message : s'il ne se lit pas, le
    // statut suffit à l'erreur.
    let _ = Read::by_ref(&mut response)
        .take(ERROR_BODY_BYTES)
        .read_to_end(&mut body);
    Err(Error::ServiceRefused {
        provider: service.provider.clone(),
        status: code.as_u16(),
        detail: (service.detail)(&body).unwrap_or_else(|| head(&String::from_utf8_lossy(&body))),
    })
}

/// Un échec avant toute réponse : délai, ou réseau.
pub(super) fn transport(service: &Service, mut source: reqwest::Error, timeout: Duration) -> Error {
    if source.is_timeout() {
        return Error::Timeout {
            provider: service.provider.clone(),
            timeout,
        };
    }
    if let Some(url) = source.url_mut() {
        url.set_query(None);
    }
    Error::Unreachable {
        provider: service.provider.clone(),
        detail: describe(&source),
    }
}

/// Un échec en lisant le corps : reqwest l'enveloppe en `io::Error`, et
/// il se traduit comme avant la réponse ; un autre délai de lecture est
/// un délai aussi.
pub(super) fn read_failure(service: &Service, source: io::Error, timeout: Duration) -> Error {
    match source.downcast::<reqwest::Error>() {
        Ok(inner) => transport(service, inner, timeout),
        Err(other) if other.kind() == io::ErrorKind::TimedOut => Error::Timeout {
            provider: service.provider.clone(),
            timeout,
        },
        Err(other) => Error::Unreachable {
            provider: service.provider.clone(),
            detail: describe(&other),
        },
    }
}

/// L'erreur et ses causes, de la plus générale à la plus précise : reqwest
/// n'écrit que la première, la cause utile est au bout.
pub(crate) fn describe(error: &dyn StdError) -> String {
    let mut text = error.to_string();
    let mut cause = error.source();
    while let Some(inner) = cause {
        text.push_str(" : ");
        text.push_str(&inner.to_string());
        cause = inner.source();
    }
    text
}

/// Les premiers caractères, jamais coupés au milieu d'un caractère.
fn head(text: &str) -> String {
    let trimmed = text.trim();
    match trimmed.char_indices().nth(DETAIL_CHARS) {
        Some((end, _)) => trimmed[..end].to_owned(),
        None => trimmed.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use crate::voice::Provider;

    use super::super::Credential;
    use super::*;

    fn service() -> Service {
        Service {
            provider: Provider::Other("test".to_owned()),
            api_url: "https://api.example.invalid",
            credential: Credential::Query("key"),
            detail: |_| None,
        }
    }

    #[test]
    fn a_read_timeout_is_told_apart_from_another_read_failure() {
        let timeout = Duration::from_secs(7);
        let timed_out = io::Error::new(io::ErrorKind::TimedOut, "trop long");
        assert_eq!(
            read_failure(&service(), timed_out, timeout),
            Error::Timeout {
                provider: Provider::Other("test".to_owned()),
                timeout
            }
        );
        let reset = io::Error::new(io::ErrorKind::ConnectionReset, "coupé");
        assert_eq!(
            read_failure(&service(), reset, timeout),
            Error::Unreachable {
                provider: Provider::Other("test".to_owned()),
                detail: "coupé".to_owned()
            }
        );
    }

    #[test]
    fn without_a_documented_message_the_head_of_the_body_is_kept() {
        assert_eq!(head("  <html>panne</html>\n"), "<html>panne</html>");
        assert_eq!(head(&"é".repeat(250)), "é".repeat(200));
        assert_eq!(head(""), "");
    }
}
