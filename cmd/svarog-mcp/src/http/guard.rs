//! La porte du transport HTTP : ce que l'adresse demandée autorise, décidé
//! avant toute liaison, et ce que chaque requête doit montrer avant
//! d'atteindre le service de `rmcp`.
//!
//! **Un serveur HTTP local qui édite des fichiers est joignable par toute
//! page web ouverte sur le poste.** Une page étrangère peut viser
//! `127.0.0.1` directement, ou faire pointer son propre nom sur la boucle
//! locale (rebinding DNS). La spécification du transport HTTP streamable
//! demande de valider `Origin` et de ne lier que la boucle locale par
//! défaut. Lu dans la source de `rmcp` 3.3.0
//! (`transport/streamable_http_server/tower.rs`) : `Host` y est déjà borné
//! aux noms de la boucle locale, ce qui arrête le rebinding ; `Origin`
//! n'est validé que si la liste est non vide, et elle l'est par défaut ;
//! le chemin n'est pas regardé ; aucune authentification n'est faite côté
//! serveur. Cette porte pose ce qui manque :
//!
//! - **`Origin`** : la liste est celle des origines du serveur lui-même.
//!   Il ne sert aucune page, donc aucune page de navigateur n'a l'une de
//!   ces origines ; une requête qui porte une autre origine, `null`
//!   comprise, est refusée par `rmcp` en 403. Une requête sans `Origin` —
//!   ce qu'envoie un client qui n'est pas un navigateur — passe.
//! - **`Host`** : sur la boucle locale, les noms de `rmcp` plus l'adresse
//!   liée, que `rmcp` ignore quand elle n'est pas `127.0.0.1` ou `::1`.
//!   Hors boucle locale, aucune vérification : un client distant nomme le
//!   serveur comme il veut, et c'est le jeton qui garde — un jeton qui
//!   passe en clair, rien ne chiffrant le transport (ADR 0016).
//! - **Jeton** : `SVAROG_MCP_TOKEN`, obligatoire hors boucle locale, et
//!   exigé partout dès qu'il est posé. Comparé par empreinte : l'égalité
//!   de `blake3::Hash` est en temps constant, et hacher d'abord efface
//!   aussi la longueur du jeton présenté. Le jeton n'est jamais journalisé,
//!   et l'en-tête `Authorization` est retiré de la requête avant `rmcp`,
//!   qui recopie les en-têtes dans ce que les outils reçoivent.
//! - **Chemin** : seul [`ENDPOINT`] est servi.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::net::{IpAddr, Ipv4Addr, Ipv6Addr, SocketAddr};

use bytes::Bytes;
use http_body_util::combinators::BoxBody;
use http_body_util::{BodyExt, Full};
use hyper::header::{AUTHORIZATION, HeaderValue, WWW_AUTHENTICATE};
use hyper::{Request, Response, StatusCode};
use rmcp::transport::streamable_http_server::StreamableHttpServerConfig;
use svarog_platform::secret::SecretString;

#[cfg(test)]
mod tests;

/// La variable d'environnement qui porte le jeton.
pub const TOKEN_VARIABLE: &str = "SVAROG_MCP_TOKEN";

/// Le seul chemin servi.
pub const ENDPOINT: &str = "/mcp";

/// Le corps d'une réponse : celui que `rmcp` rend, et donc celui des refus.
pub type Body = BoxBody<Bytes, Infallible>;

/// Une adresse hors de la boucle locale, sans jeton posé : rien ne se lie.
#[derive(Debug, thiserror::Error)]
#[error("--http {addr} : adresse hors de la boucle locale, {TOKEN_VARIABLE} doit porter un jeton")]
pub struct TokenRequired {
    /// L'adresse refusée.
    pub addr: SocketAddr,
}

/// Ce qu'une requête n'a pas montré.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Refusal {
    /// Jeton exigé, absent ou faux.
    Unauthorized,
    /// Un autre chemin que [`ENDPOINT`].
    NotFound,
}

/// La porte, décidée pour une adresse.
///
/// Pas de `Debug` : l'empreinte du jeton n'est pas le jeton, mais un jeton
/// court se retrouverait depuis elle.
pub struct Gate {
    /// L'empreinte du jeton exigé, s'il est posé.
    expected: Option<blake3::Hash>,
    /// L'adresse demandée est sur la boucle locale.
    local: bool,
}

impl Gate {
    /// La porte de `addr`, le jeton lu dans `env` sous [`TOKEN_VARIABLE`].
    ///
    /// Une valeur faite de blancs n'est pas un jeton ; une valeur entourée
    /// de blancs est lue sans eux, parce qu'un en-tête HTTP les perd en
    /// route. `::ffff:127.0.0.1` n'est pas tenue pour locale : une adresse
    /// IPv4 dans une adresse IPv6 n'est pas ce qu'on croit lire.
    ///
    /// # Errors
    ///
    /// [`TokenRequired`] hors de la boucle locale sans jeton.
    pub fn open(addr: SocketAddr, env: &BTreeMap<String, String>) -> Result<Self, TokenRequired> {
        let token = env
            .get(TOKEN_VARIABLE)
            .map(|value| value.trim())
            .filter(|value| !value.is_empty())
            .map(SecretString::new);
        let local = addr.ip().is_loopback();
        if token.is_none() && !local {
            return Err(TokenRequired { addr });
        }
        Ok(Self {
            expected: token.map(|token| blake3::hash(token.expose_secret().as_bytes())),
            local,
        })
    }

    /// Un jeton est exigé de chaque requête.
    #[must_use]
    pub const fn requires_token(&self) -> bool {
        self.expected.is_some()
    }

    /// Laisse passer `request` vers `rmcp`, son `Authorization` retiré.
    ///
    /// Le jeton se juge avant le chemin : sans lui, rien ne dit quels
    /// chemins existent.
    ///
    /// # Errors
    ///
    /// [`Refusal`] : ce que la requête n'a pas montré.
    pub fn admit<B>(&self, request: &mut Request<B>) -> Result<(), Refusal> {
        let presented = request.headers_mut().remove(AUTHORIZATION);
        if let Some(expected) = &self.expected {
            let token = presented.as_ref().and_then(bearer);
            if !token.is_some_and(|token| blake3::hash(token) == *expected) {
                return Err(Refusal::Unauthorized);
            }
        }
        if request.uri().path() != ENDPOINT {
            return Err(Refusal::NotFound);
        }
        Ok(())
    }

    /// La configuration du service de `rmcp` pour un serveur lié à `bound`.
    ///
    /// Le mode de session hérité est le défaut de `rmcp` 3.3.0, et il est
    /// écrit ici parce que les notifications du projet en dépendent
    /// (SV-276, ADR 0017) : c'est lui qui donne à un client une session,
    /// donc un flux `GET` où le serveur lui écrit hors de toute requête, un
    /// abonnement qui dure d'une requête à l'autre, et une place qui
    /// distingue ses écritures de celles des autres. Sans lui, et sans
    /// magasin d'événements, `rmcp` refuse tout `GET` en `405`.
    #[must_use]
    pub fn config(&self, bound: SocketAddr) -> StreamableHttpServerConfig {
        let config = StreamableHttpServerConfig::default()
            .with_legacy_session_mode(true)
            .with_allowed_origins(origins(bound));
        if self.local {
            config.with_allowed_hosts(hosts(bound.ip()))
        } else {
            config.disable_allowed_hosts()
        }
    }
}

impl Refusal {
    /// La réponse HTTP du refus.
    #[must_use]
    pub fn response(self) -> Response<Body> {
        let (status, text) = match self {
            Self::Unauthorized => (StatusCode::UNAUTHORIZED, "jeton absent ou refusé"),
            Self::NotFound => (StatusCode::NOT_FOUND, "seul /mcp est servi"),
        };
        let mut response = Response::new(Full::new(Bytes::from_static(text.as_bytes())).boxed());
        *response.status_mut() = status;
        if self == Self::Unauthorized {
            response
                .headers_mut()
                .insert(WWW_AUTHENTICATE, HeaderValue::from_static("Bearer"));
        }
        response
    }
}

/// Le jeton d'un `Authorization: Bearer <jeton>` ; le schéma se lit sans
/// casse (RFC 9110 § 11.1).
fn bearer(value: &HeaderValue) -> Option<&[u8]> {
    let (scheme, token) = value.as_bytes().split_at_checked(b"Bearer ".len())?;
    scheme.eq_ignore_ascii_case(b"Bearer ").then_some(token)
}

/// Les adresses de la boucle locale sous lesquelles le serveur se nomme,
/// plus celle qu'il a liée ; l'adresse « toutes interfaces » n'en est pas
/// une.
fn own_addresses(bound: IpAddr) -> Vec<IpAddr> {
    let mut addresses = vec![
        IpAddr::V4(Ipv4Addr::LOCALHOST),
        IpAddr::V6(Ipv6Addr::LOCALHOST),
    ];
    if !bound.is_unspecified() && !addresses.contains(&bound) {
        addresses.push(bound);
    }
    addresses
}

/// Les noms admis dans `Host` sur la boucle locale, port libre.
fn hosts(bound: IpAddr) -> Vec<String> {
    let mut hosts = vec!["localhost".to_owned()];
    hosts.extend(own_addresses(bound).iter().map(IpAddr::to_string));
    hosts
}

/// Les origines du serveur lui-même, au port lié : celles d'aucune page.
fn origins(bound: SocketAddr) -> Vec<String> {
    let mut origins = vec![format!("http://localhost:{}", bound.port())];
    origins.extend(
        own_addresses(bound.ip())
            .into_iter()
            .map(|ip| format!("http://{}", SocketAddr::new(ip, bound.port()))),
    );
    origins
}
