//! Les fournisseurs vus de la fenêtre : la clé au trousseau et jamais
//! dans le livre, la confirmation d'un premier envoi, retenue, et un envoi
//! refusé qui ne part pas.

use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::json;

use super::keyring::Memory;
use super::web::{Answer, Seen, Web};
use super::{TestResult, runtime};
use crate::client::Wake;
use crate::provider::book::Book;
use crate::provider::catalog::Known;
use crate::provider::desk::{PlugRefusal, Providers, Setup, State};
use crate::provider::error::ProviderError;
use crate::provider::http::Endpoints;
use crate::provider::kind::{Ask, Capability, Made, TextAsk};

const KEY: &str = "cle-de-test-5678";

/// Personne à réveiller : l'épreuve lit en boucle.
struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

fn models(seen: &Seen) -> Answer {
    let body = if seen.path.starts_with("/v1/models") {
        json!({ "data": [{ "id": "claude-neuf" }] })
    } else {
        json!({ "content": [{ "type": "text", "text": "écrit" }] })
    };
    (200, "application/json", body.to_string().into_bytes())
}

/// Les fournisseurs sur `keyring`, Anthropic simulé à `base`.
fn providers(runtime: &tokio::runtime::Runtime, keyring: &Memory, base: &str) -> Providers {
    let setup = Setup {
        endpoints: Endpoints {
            anthropic: base.into(),
            ..Endpoints::default()
        },
        work: std::env::temp_dir().join(format!("svarog-fournisseurs-{}", std::process::id())),
        local: None,
    };
    Providers::new(
        runtime.handle().clone(),
        Arc::new(keyring.clone()),
        Arc::new(Asleep),
        (Book::default(), setup),
    )
}

/// Range les issues jusqu'à ce que `account` ne soit plus en vol.
fn settled(providers: &mut Providers, account: &str) -> Result<Option<State>, String> {
    let start = Instant::now();
    loop {
        providers.settle();
        let state = providers.states.get(account).cloned();
        if !matches!(state, Some(State::Busy(_))) {
            return Ok(state);
        }
        if start.elapsed() > Duration::from_secs(5) {
            return Err(format!("{account} toujours en vol"));
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

/// LE CRITÈRE : la clé va au trousseau, jamais dans le fichier.
#[test]
fn a_plugged_key_goes_to_the_keyring_and_never_into_the_book() -> TestResult {
    let runtime = runtime()?;
    let keyring = Memory::default();
    let mut providers = providers(&runtime, &keyring, "http://127.0.0.1:9");
    providers.plug(Known::Anthropic, &format!("  {KEY}\n"))?;
    settled(&mut providers, "anthropic")?;
    assert_eq!(keyring.get("anthropic").as_deref(), Some(KEY));
    let written = providers.take_book().ok_or("livre inchangé")?.write()?;
    let written = String::from_utf8(written)?;
    assert!(written.contains("anthropic"), "{written}");
    assert!(!written.contains(KEY), "{written}");
    Ok(())
}

/// LE CRITÈRE : sans trousseau, la clé n'est gardée nulle part, et le
/// refus le dit.
#[test]
fn without_a_keyring_a_key_is_refused_and_kept_nowhere() -> TestResult {
    let runtime = runtime()?;
    let keyring = Memory {
        absent: Some("secret-tool absent".into()),
        ..Memory::default()
    };
    let mut providers = providers(&runtime, &keyring, "http://127.0.0.1:9");
    assert_eq!(
        providers.plug(Known::OpenAi, KEY),
        Err(PlugRefusal::NoKeyring)
    );
    assert!(keyring.get("openai").is_none());
    assert!(providers.take_book().is_none());
    Ok(())
}

/// LE CRITÈRE : rien ne part avant la confirmation du premier envoi, et
/// Svarog s'en souvient.
#[test]
fn a_first_try_waits_for_its_confirmation_which_is_remembered() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, models)?;
    let keyring = Memory::default();
    keyring.put("anthropic", KEY);
    let mut providers = providers(&runtime, &keyring, &web.base);
    providers.try_out("anthropic");
    std::thread::sleep(Duration::from_millis(100));
    assert!(web.seen().is_empty(), "parti sans confirmation");
    providers.confirm(true);
    let state = settled(&mut providers, "anthropic")?;
    assert!(matches!(state, Some(State::Ready(_))), "{state:?}");
    providers.try_out("anthropic");
    assert!(providers.waiting.is_none(), "redemandé");
    settled(&mut providers, "anthropic")?;
    assert_eq!(web.seen().len(), 2);
    Ok(())
}

#[test]
fn a_declined_send_never_leaves_and_says_so() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, models)?;
    let keyring = Memory::default();
    keyring.put("anthropic", KEY);
    let mut providers = providers(&runtime, &keyring, &web.base);
    let mut ticket = providers.send("anthropic", Ask::Text(TextAsk::default()));
    providers.confirm(false);
    assert_eq!(ticket.poll(), Some(Err(ProviderError::Declined)));
    std::thread::sleep(Duration::from_millis(100));
    assert!(web.seen().is_empty());
    assert!(!providers.book.consents.contains("anthropic"));
    Ok(())
}

#[test]
fn a_confirmed_send_brings_back_what_the_provider_made() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, models)?;
    let keyring = Memory::default();
    keyring.put("anthropic", KEY);
    let mut providers = providers(&runtime, &keyring, &web.base);
    let mut ticket = providers.send("anthropic", Ask::Text(TextAsk::default()));
    providers.confirm(true);
    let start = Instant::now();
    let made = loop {
        if let Some(made) = ticket.poll() {
            break made;
        }
        if start.elapsed() > Duration::from_secs(5) {
            return Err("aucune réponse".into());
        }
        std::thread::sleep(Duration::from_millis(10));
    };
    assert_eq!(made, Ok(Made::Text("écrit".into())));
    Ok(())
}

#[test]
fn only_plugged_providers_that_know_the_kind_are_offered() -> TestResult {
    let runtime = runtime()?;
    let keyring = Memory::default();
    let mut providers = providers(&runtime, &keyring, "http://127.0.0.1:9");
    providers.plug(Known::Anthropic, KEY)?;
    providers.plug(Known::ElevenLabs, KEY)?;
    settled(&mut providers, "anthropic")?;
    settled(&mut providers, "elevenlabs")?;
    let accounts = |capability| -> Vec<String> {
        providers
            .able(capability)
            .into_iter()
            .map(|offer| offer.account)
            .collect()
    };
    assert_eq!(accounts(Capability::Text), ["anthropic"]);
    assert_eq!(accounts(Capability::Music), ["elevenlabs"]);
    assert!(accounts(Capability::Image).is_empty());
    Ok(())
}

#[test]
fn unplugging_forgets_the_key_from_the_keyring() -> TestResult {
    let runtime = runtime()?;
    let keyring = Memory::default();
    let mut providers = providers(&runtime, &keyring, "http://127.0.0.1:9");
    providers.plug(Known::OpenAi, KEY)?;
    settled(&mut providers, "openai")?;
    providers.unplug("openai");
    settled(&mut providers, "openai")?;
    assert!(keyring.get("openai").is_none());
    assert!(!providers.book.plugged.contains("openai"));
    Ok(())
}
