//! Le client bloquant et ce qu'il fait de chaque requête : la clé là où le
//! service la lit, l'envoi et ses reprises, le plafond de réponse, et
//! l'expurgation de ce qui sort.
//!
//! La clé n'est jamais un en-tête par défaut du client, dont `Debug` les
//! montre : elle part dans chaque requête depuis la [`SecretString`], en
//! en-tête marqué sensible ou en paramètre d'URL selon le service. Aucune
//! redirection n'est suivie : une réponse 3xx enverrait la clé vers un
//! autre hôte. Le journal n'écrit que le chemin de l'URL, jamais sa
//! requête. Et toute erreur qui sort d'ici est passée au crible : le
//! réseau répète l'URL demandée, un mandataire ou une page d'erreur la
//! citent aussi — la clé y est remplacée avant que l'erreur ne remonte.

use std::io::Read;
use std::thread;

use reqwest::Url;
use reqwest::blocking::{Client, Request, RequestBuilder, Response};
use reqwest::header::{CONTENT_TYPE, HeaderValue};
use svarog_platform::secret::SecretString;

use crate::error::Error;

use super::{Credential, Endpoint, Reply, Service, retry, status, tls};

#[cfg(test)]
mod tests;

/// Ce qui remplace la clé dans une erreur qui la citait.
const MASK: &str = "[masqué]";

/// Le client et ce qu'il faut pour chaque requête.
#[derive(Debug)]
pub(crate) struct Transport {
    client: Client,
    service: Service,
    api_key: SecretString,
    endpoint: Endpoint,
}

impl Transport {
    /// Construit le client, avec la pile TLS.
    ///
    /// # Errors
    ///
    /// [`Error::Unreachable`] si la pile TLS ne se construit pas.
    pub(crate) fn new(
        service: Service,
        endpoint: Endpoint,
        api_key: SecretString,
    ) -> Result<Self, Error> {
        let tls = tls::client_config().map_err(|source| Error::Unreachable {
            provider: service.provider.clone(),
            detail: format!("pile TLS : {source}"),
        })?;
        let client = Client::builder()
            .tls_backend_preconfigured(tls)
            .redirect(reqwest::redirect::Policy::none())
            .timeout(endpoint.timeout)
            .user_agent("svarog-speech")
            .build()
            .map_err(|source| Error::Unreachable {
                provider: service.provider.clone(),
                detail: format!("client HTTP : {}", status::describe(&source)),
            })?;
        Ok(Self {
            client,
            service,
            api_key,
            endpoint,
        })
    }

    /// `GET` sur `segments`, joints au chemin de l'hôte, avec `query`.
    ///
    /// # Errors
    ///
    /// Celles de [`Transport::send`].
    pub(crate) fn get(&self, segments: &[&str], query: &[(&str, &str)]) -> Result<Reply, Error> {
        self.send(self.client.get(self.url(segments, query)))
    }

    /// `POST` d'un corps JSON sur `segments`, avec `query`.
    ///
    /// # Errors
    ///
    /// Celles de [`Transport::send`].
    pub(crate) fn post_json(
        &self,
        segments: &[&str],
        query: &[(&str, &str)],
        body: Vec<u8>,
    ) -> Result<Reply, Error> {
        let request = self
            .client
            .post(self.url(segments, query))
            .header(CONTENT_TYPE, "application/json")
            .body(body);
        self.send(request)
    }

    fn url(&self, segments: &[&str], query: &[(&str, &str)]) -> Url {
        let mut url = self.endpoint.base_url.clone();
        // L'hôte fixé est une URL avec autorité : `path_segments_mut` ne
        // refuse que les URL sans (`mailto:`), la fixe n'en est pas une.
        if let Ok(mut path) = url.path_segments_mut() {
            path.pop_if_empty().extend(segments);
        }
        for (name, value) in query {
            url.query_pairs_mut().append_pair(name, value);
        }
        url
    }

    /// Met la clé dans `request`, là où le service la lit.
    fn authenticate(&self, request: &mut Request) -> Result<(), Error> {
        let key = self.api_key.expose_secret();
        match self.service.credential {
            Credential::Header(name) => {
                // Une clé qui ne tient pas dans un en-tête ne sera jamais
                // acceptée : c'est un refus, sans la montrer.
                let mut value = HeaderValue::from_str(key).map_err(|_| Error::Unauthorized {
                    provider: self.service.provider.clone(),
                })?;
                value.set_sensitive(true);
                request.headers_mut().insert(name, value);
            }
            Credential::Query(name) => {
                request.url_mut().query_pairs_mut().append_pair(name, key);
            }
        }
        Ok(())
    }

    /// Envoie, jusqu'à `attempts` fois quand le service répond 429, en
    /// attendant ce que `Retry-After` demande entre deux ; toute erreur qui
    /// en sort est expurgée de la clé.
    fn send(&self, request: RequestBuilder) -> Result<Reply, Error> {
        self.exchange(request).map_err(|error| self.scrub(error))
    }

    fn exchange(&self, request: RequestBuilder) -> Result<Reply, Error> {
        let mut template = request
            .build()
            .map_err(|source| status::transport(&self.service, source, self.endpoint.timeout))?;
        self.authenticate(&mut template)?;
        let mut attempt = 1;
        loop {
            let response = self.execute(&template)?;
            let code = response.status().as_u16();
            tracing::debug!(
                provider = ?self.service.provider,
                method = %template.method(),
                path = template.url().path(),
                status = code,
                attempt,
                "le service a répondu"
            );
            if code != status::TOO_MANY_REQUESTS {
                return status::accept(&self.service, response)
                    .and_then(|accepted| self.read_body(accepted));
            }
            if attempt >= self.endpoint.attempts {
                return Err(Error::RateLimited {
                    provider: self.service.provider.clone(),
                    attempts: attempt,
                });
            }
            let wait = retry::delay(response.headers(), attempt);
            tracing::warn!(
                provider = ?self.service.provider,
                attempt,
                wait_secs = wait.as_secs(),
                "le service limite le débit"
            );
            thread::sleep(wait);
            attempt += 1;
        }
    }

    fn execute(&self, template: &Request) -> Result<Response, Error> {
        // Le corps est en mémoire : `try_clone` ne rend `None` que pour un
        // flux, et rien ici n'en envoie.
        let request = template.try_clone().ok_or_else(|| Error::Unreachable {
            provider: self.service.provider.clone(),
            detail: "requête non rejouable".to_owned(),
        })?;
        self.client
            .execute(request)
            .map_err(|source| status::transport(&self.service, source, self.endpoint.timeout))
    }

    // Le plafond vaut avant de lire (`Content-Length`) et pendant : un
    // corps en morceaux n'annonce pas sa taille.
    fn read_body(&self, mut response: Response) -> Result<Reply, Error> {
        let max = self.endpoint.max_response_bytes;
        let too_large = || Error::ResponseTooLarge {
            provider: self.service.provider.clone(),
            max,
        };
        if response.content_length().is_some_and(|length| length > max) {
            return Err(too_large());
        }
        let headers = response.headers().clone();
        let mut body = Vec::new();
        Read::by_ref(&mut response)
            .take(max.saturating_add(1))
            .read_to_end(&mut body)
            .map_err(|source| status::read_failure(&self.service, source, self.endpoint.timeout))?;
        if u64::try_from(body.len()).is_ok_and(|length| length > max) {
            return Err(too_large());
        }
        Ok(Reply { headers, body })
    }

    /// La clé, si le texte d'une erreur la cite, en est retirée. Les
    /// variantes qui portent un texte libre sont les seules concernées.
    fn scrub(&self, error: Error) -> Error {
        let mask = |detail: String| detail.replace(self.api_key.expose_secret(), MASK);
        match error {
            Error::Unreachable { provider, detail } => Error::Unreachable {
                provider,
                detail: mask(detail),
            },
            Error::ServiceRefused {
                provider,
                status,
                detail,
            } => Error::ServiceRefused {
                provider,
                status,
                detail: mask(detail),
            },
            other => other,
        }
    }
}
