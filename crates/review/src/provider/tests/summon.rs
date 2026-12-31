//! Les fournisseurs hors de la fenêtre (SV-472) : ce que le serveur MCP
//! de Svarog joint, d'après le livre et le trousseau ; et ce qu'un compte
//! accepte pour un son.

use std::sync::Arc;

use super::keyring::Memory;
use super::web::Web;
use super::{TestResult, runtime};
use crate::provider::book::Book;
use crate::provider::build::summon;
use crate::provider::catalog::Known;
use crate::provider::desk::Setup;
use crate::provider::error::ProviderError;
use crate::provider::http::Endpoints;
use crate::provider::kind::{Capability, SoundAsk};
use crate::provider::terms::Billing;

const KEY: &str = "cle-de-test-9012";

fn setup(base: &str) -> Setup {
    Setup {
        endpoints: Endpoints {
            elevenlabs: base.into(),
            ..Endpoints::default()
        },
        work: std::env::temp_dir().join(format!("svarog-convoque-{}", std::process::id())),
        local: None,
    }
}

fn whoosh() -> SoundAsk {
    SoundAsk {
        kind: Capability::Effect,
        prompt: "un whoosh court".into(),
        voice: None,
        millis: Some(1_000),
        reference: None,
    }
}

/// Le livre que `json` écrit.
fn book(json: &str) -> Book {
    Book::read(json.as_bytes())
}

fn keyring() -> Arc<Memory> {
    let keyring = Memory::default();
    keyring.put("elevenlabs", KEY);
    Arc::new(keyring)
}

/// LE CRITÈRE : un compte que la fenêtre n'a pas branché ne sert pas.
#[test]
fn an_unplugged_account_is_not_summoned() -> TestResult {
    let runtime = runtime()?;
    let summoned = runtime.block_on(summon("elevenlabs", &Book::default(), setup(""), keyring()));
    assert_eq!(summoned.err(), Some(ProviderError::Unplugged));
    Ok(())
}

/// LE CRITÈRE : la confirmation du premier envoi reste un geste fait dans
/// la fenêtre ; un agent ne la donne pas.
#[test]
fn an_account_never_confirmed_in_the_window_is_not_summoned() -> TestResult {
    let runtime = runtime()?;
    let plugged = book(r#"{"plugged": ["elevenlabs"]}"#);
    let summoned = runtime.block_on(summon("elevenlabs", &plugged, setup(""), keyring()));
    assert_eq!(summoned.err(), Some(ProviderError::Unconfirmed));
    Ok(())
}

#[test]
fn a_confirmed_account_is_summoned_with_its_key_from_the_keyring() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| (200, "audio/mpeg", b"ID3-whoosh".to_vec()))?;
    let ready = book(r#"{"plugged": ["elevenlabs"], "consents": ["elevenlabs"]}"#);
    let provider = runtime.block_on(summon("elevenlabs", &ready, setup(&web.base), keyring()))?;
    let media = runtime.block_on(provider.sound(&whoosh()))?;
    assert_eq!(media.bytes, b"ID3-whoosh");
    assert_eq!(web.seen()[0].headers["xi-api-key"], KEY);
    Ok(())
}

/// LE CRITÈRE (SV-472) : un fournisseur qui ne prend pas d'exemple le dit,
/// et rien ne part.
#[test]
fn elevenlabs_refuses_an_example_without_sending_anything() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| (200, "audio/mpeg", b"ID3".to_vec()))?;
    let ready = book(r#"{"plugged": ["elevenlabs"], "consents": ["elevenlabs"]}"#);
    let provider = runtime.block_on(summon("elevenlabs", &ready, setup(&web.base), keyring()))?;
    let ask = SoundAsk {
        reference: Some("/un/exemple.wav".into()),
        ..whoosh()
    };
    assert_eq!(
        runtime.block_on(provider.sound(&ask)),
        Err(ProviderError::NoExample)
    );
    assert!(web.seen().is_empty());
    Ok(())
}

#[test]
fn a_voice_billed_by_the_character_tells_its_cost_before_sending() {
    let terms = Known::ElevenLabs.terms(Capability::Voice);
    assert_eq!(terms.billing, Some(Billing::Characters));
    assert_eq!(
        terms.cost("Bonjour"),
        "Coût : 7 caractères décomptés du crédit"
    );
    let unknown = Known::ElevenLabs.terms(Capability::Music);
    assert_eq!(
        unknown.cost("lo-fi"),
        "Coût : non annoncé par le fournisseur"
    );
}

#[test]
fn only_what_a_provider_takes_is_offered() {
    let effect = Known::ElevenLabs.terms(Capability::Effect);
    let voice = Known::OpenAi.terms(Capability::Voice);
    assert!(effect.millis.is_some() && effect.voice.is_none() && !effect.reference);
    assert!(voice.millis.is_none() && voice.voice.is_some_and(|voice| !voice.required));
}
