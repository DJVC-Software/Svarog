//! Le consentement OAuth de `YouTube` pour une application de bureau
//! (documentation lue le 25/12/2026 :
//! <https://developers.google.com/identity/protocols/oauth2/native-app>) :
//! la page de consentement avec `PKCE` (`S256`) et un `state` tiré au
//! hasard, la redirection vers la porte locale, l'échange du code contre
//! un jeton de rafraîchissement, puis, à chaque appel, un jeton d'accès
//! rafraîchi, gardé en mémoire jusqu'à son expiration.

use std::collections::HashMap;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::{Method, Url};
use serde::Deserialize;
use sha2::{Digest, Sha256};
use svarog_platform::secret::SecretString;

use super::api::{Ask, Google, call, form, read};
use super::key::{Client, grant, line};
use super::loopback;
use crate::connector::{Fault, Opener};
use crate::web::Web;

/// Ce que Svarog demande : gérer les vidéos de la chaîne, les envoyer, les
/// programmer, les supprimer, et lire leurs chiffres.
const SCOPE: &str = "https://www.googleapis.com/auth/youtube";
/// La marge avant l'expiration d'un jeton d'accès.
const MARGIN: Duration = Duration::from_secs(60);

/// Ce que l'échange ou le rafraîchissement rendent.
#[derive(Deserialize)]
struct Granted {
    access_token: String,
    #[serde(default)]
    expires_in: u64,
    #[serde(default)]
    refresh_token: Option<String>,
}

/// `bytes` octets tirés au hasard, en base64 pour une adresse.
fn random(bytes: usize) -> Result<String, Fault> {
    let mut drawn = vec![0_u8; bytes];
    getrandom::fill(&mut drawn).map_err(|error| Fault::Unreachable(error.to_string()))?;
    Ok(URL_SAFE_NO_PAD.encode(drawn))
}

/// La page de consentement de `client`, qui renvoie vers `redirect`.
fn page(
    google: &Google,
    client: &Client,
    redirect: &str,
    (challenge, state): (&str, &str),
) -> Result<String, Fault> {
    let query = [
        ("client_id", client.id.as_str()),
        ("redirect_uri", redirect),
        ("response_type", "code"),
        ("scope", SCOPE),
        ("code_challenge", challenge),
        ("code_challenge_method", "S256"),
        ("state", state),
    ];
    let url = Url::parse_with_params(&google.consent, query)
        .map_err(|error| Fault::Refused(format!("adresse : {error}")))?;
    Ok(url.into())
}

/// La clé que le consentement de l'utilisateur donne à `client` : la
/// page ouverte par `open`, le code reçu à la porte locale, échangé
/// contre un jeton de rafraîchissement.
pub(super) async fn authorize(
    web: &Web,
    google: &Google,
    client: Client,
    open: Opener,
) -> Result<SecretString, Fault> {
    let verifier = random(32)?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    let state = random(16)?;
    let door = loopback::open().await?;
    let redirect = door.redirect.clone();
    open(page(google, &client, &redirect, (&challenge, &state))?);
    let code = door.code(&state).await?;
    let mut pairs = vec![
        ("code", code.as_str()),
        ("client_id", client.id.as_str()),
        ("redirect_uri", redirect.as_str()),
        ("grant_type", "authorization_code"),
        ("code_verifier", verifier.as_str()),
    ];
    if !client.secret.expose_secret().is_empty() {
        pairs.push(("client_secret", client.secret.expose_secret()));
    }
    let granted: Granted = read(&call(web, None, token(google, &pairs)).await?)?;
    let refresh = granted.refresh_token.ok_or_else(|| {
        Fault::Refused("Google n'a pas rendu de jeton de rafraîchissement".into())
    })?;
    Ok(line(&client, &refresh))
}

/// La requête de jeton, `pairs` en formulaire.
fn token(google: &Google, pairs: &[(&str, &str)]) -> Ask {
    Ask {
        method: Method::POST,
        url: google.token.clone(),
        headers: Vec::new(),
        body: Some((form(pairs), "application/x-www-form-urlencoded".into())),
        long: false,
    }
}

/// Les jetons d'accès rafraîchis, sous l'empreinte de leur clé, et leur
/// expiration.
#[derive(Debug, Default)]
pub(super) struct Tokens(Mutex<HashMap<[u8; 32], (SecretString, Instant)>>);

impl Tokens {
    /// Un jeton d'accès pour `key` : celui gardé s'il vit encore, sinon
    /// un rafraîchi.
    pub(super) async fn access(
        &self,
        web: &Web,
        google: &Google,
        key: &SecretString,
    ) -> Result<SecretString, Fault> {
        let print: [u8; 32] = Sha256::digest(key.expose_secret().as_bytes()).into();
        let now = Instant::now();
        let kept = self
            .0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .get(&print)
            .cloned();
        if let Some((access, _)) = kept.filter(|(_, until)| *until > now + MARGIN) {
            return Ok(access);
        }
        let (client, refresh) = grant(key)?;
        let mut pairs = vec![
            ("client_id", client.id.as_str()),
            ("grant_type", "refresh_token"),
            ("refresh_token", refresh.expose_secret()),
        ];
        if !client.secret.expose_secret().is_empty() {
            pairs.push(("client_secret", client.secret.expose_secret()));
        }
        let granted: Granted = read(&call(web, None, token(google, &pairs)).await?)?;
        let access = SecretString::new(granted.access_token);
        let until = now + Duration::from_secs(granted.expires_in);
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .insert(print, (access.clone(), until));
        Ok(access)
    }
}
