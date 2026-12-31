//! Le consentement : la page ouverte avec `PKCE` et `state`, le navigateur
//! simulé qui revient à la porte locale avec un code, l'échange contre un
//! jeton de rafraîchissement, et la clé qui en sort.

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use reqwest::Url;
use sha2::{Digest, Sha256};
use svarog_platform::secret::SecretString;

use super::served;
use crate::connector::{Connector, Opener};
use crate::web::Web;
use crate::web::fake::json;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Les paires d'une requête ou d'un formulaire `query`.
fn pairs(query: &str) -> Vec<(String, String)> {
    let url = Url::parse(&format!("http://f.invalid/?{query}"));
    url.map(|url| url.query_pairs().into_owned().collect())
        .unwrap_or_default()
}

/// La valeur de `name` parmi `pairs`.
fn field(pairs: &[(String, String)], name: &str) -> Option<String> {
    pairs
        .iter()
        .find(|(key, _)| key == name)
        .map(|(_, value)| value.clone())
}

/// Le navigateur de l'épreuve : il lit la page de consentement et revient
/// à la redirection avec `code`, ou avec le refus de l'utilisateur.
fn browser(answer: &'static str, pages: std::sync::mpsc::Sender<String>) -> Opener {
    Box::new(move |page: String| {
        let _kept = pages.send(page.clone());
        tokio::spawn(async move {
            let url = Url::parse(&page).ok()?;
            let said = |name: &str| {
                url.query_pairs()
                    .find(|(key, _)| key == name)
                    .map(|(_, value)| value.into_owned())
            };
            let back = format!(
                "{}/?{answer}&state={}",
                said("redirect_uri")?,
                said("state")?
            );
            Web::new().send(|client| client.get(back)).await.ok()
        });
    })
}

#[tokio::test]
async fn the_consent_exchanges_its_code_for_a_kept_refresh_token() -> TestResult {
    let (fake, youtube, _key) = served().await?;
    let granted = r#"{"access_token": "ya29.a", "expires_in": 3599, "refresh_token": "1//0g-neuf", "token_type": "Bearer"}"#;
    fake.route("POST", "/token", vec![json(200, granted)]);
    let (pages, seen) = std::sync::mpsc::channel();
    let pasted = SecretString::new("123-abc.apps.googleusercontent.com:GOCSPX-s");
    let key = youtube
        .authorize(&pasted, browser("code=4%2F0Ab-code", pages))
        .await?;
    assert_eq!(
        key.expose_secret(),
        "123-abc.apps.googleusercontent.com:GOCSPX-s:1//0g-neuf"
    );
    let page = Url::parse(&seen.recv()?)?;
    let page = pairs(page.query().unwrap_or_default());
    assert!(field(&page, "redirect_uri").is_some_and(|uri| uri.starts_with("http://127.0.0.1:")));
    assert_eq!(
        field(&page, "code_challenge_method").as_deref(),
        Some("S256")
    );
    let heard = fake.heard();
    let exchange = heard
        .iter()
        .find(|heard| heard.path == "/token")
        .ok_or("aucun échange")?;
    let form = pairs(&String::from_utf8_lossy(&exchange.body));
    assert_eq!(field(&form, "code").as_deref(), Some("4/0Ab-code"));
    let verifier = field(&form, "code_verifier").ok_or("aucun vérificateur")?;
    let challenge = URL_SAFE_NO_PAD.encode(Sha256::digest(verifier.as_bytes()));
    assert_eq!(field(&page, "code_challenge"), Some(challenge));
    Ok(())
}

#[tokio::test]
async fn a_refused_consent_says_so() -> TestResult {
    let (_fake, youtube, _key) = served().await?;
    let (pages, _seen) = std::sync::mpsc::channel();
    let pasted = SecretString::new("123-abc.apps.googleusercontent.com");
    let refused = youtube
        .authorize(&pasted, browser("error=access_denied", pages))
        .await;
    assert_eq!(
        refused.err().map(|error| error.to_string()).as_deref(),
        Some("YouTube refuse la requête : tu as refusé l'accès")
    );
    Ok(())
}

#[tokio::test]
async fn a_pasted_password_is_refused_before_any_page() -> TestResult {
    let (_fake, youtube, _key) = served().await?;
    let (pages, seen) = std::sync::mpsc::channel();
    let refused = youtube
        .authorize(
            &SecretString::new("mon-mot-de-passe"),
            browser("code=x", pages),
        )
        .await;
    assert!(refused.is_err());
    assert!(seen.try_recv().is_err());
    Ok(())
}
