//! L'attente entre deux essais quand le service répond 429.
//!
//! `Retry-After` en secondes, comme le service l'envoie, sinon une seconde
//! par essai déjà fait ; la forme en date HTTP est traitée comme absente,
//! l'analyser demanderait une bibliothèque pour un cas que le service
//! n'a pas. L'attente est bornée : au-delà de trente secondes l'appelant
//! préfère l'erreur, et un en-tête aberrant ne bloque pas un fil.

use std::time::Duration;

use reqwest::header::{HeaderMap, RETRY_AFTER};

/// Attente maximale entre deux essais, quoi que `Retry-After` demande.
const MAX_WAIT: Duration = Duration::from_secs(30);

/// L'attente avant l'essai qui suit `attempt`, le premier valant `1`.
pub(super) fn delay(headers: &HeaderMap, attempt: u32) -> Duration {
    let asked = headers
        .get(RETRY_AFTER)
        .and_then(|value| value.to_str().ok())
        .and_then(|text| text.trim().parse::<u64>().ok())
        .map(Duration::from_secs);
    asked
        .unwrap_or_else(|| Duration::from_secs(u64::from(attempt)))
        .min(MAX_WAIT)
}

#[cfg(test)]
mod tests {
    use reqwest::header::HeaderValue;

    use super::*;

    fn headers(retry_after: Option<&str>) -> HeaderMap {
        let mut headers = HeaderMap::new();
        if let Some(value) = retry_after {
            headers.insert(
                RETRY_AFTER,
                HeaderValue::from_str(value).unwrap_or_else(|_| HeaderValue::from_static("")),
            );
        }
        headers
    }

    #[test]
    fn retry_after_in_seconds_is_honoured_and_capped() {
        assert_eq!(delay(&headers(Some("3")), 1), Duration::from_secs(3));
        assert_eq!(delay(&headers(Some(" 0 ")), 2), Duration::ZERO);
        assert_eq!(delay(&headers(Some("3600")), 1), Duration::from_secs(30));
    }

    #[test]
    fn without_a_usable_retry_after_the_wait_grows_with_the_attempt() {
        assert_eq!(delay(&headers(None), 1), Duration::from_secs(1));
        assert_eq!(delay(&headers(None), 2), Duration::from_secs(2));
        let http_date = headers(Some("Wed, 21 Oct 2015 07:28:00 GMT"));
        assert_eq!(delay(&http_date, 1), Duration::from_secs(1));
    }
}
