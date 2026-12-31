//! Les adaptateurs distants contre leur service simulé : où part la clé,
//! ce que chaque appel envoie, et ce qu'un refus dit.

use serde_json::json;
use svarog_platform::secret::SecretString;

use super::web::{Answer, Seen, Web};
use super::{TestResult, runtime};
use crate::provider::anthropic::Anthropic;
use crate::provider::elevenlabs::ElevenLabs;
use crate::provider::error::ProviderError;
use crate::provider::kind::{Capability, SoundAsk, TextAsk};
use crate::provider::openai::OpenAi;
use crate::provider::port::Provider;

const KEY: &str = "cle-de-test-1234";

fn key() -> SecretString {
    SecretString::new(KEY)
}

fn ok(body: &serde_json::Value) -> Answer {
    (200, "application/json", body.to_string().into_bytes())
}

fn anthropic(seen: &Seen) -> Answer {
    if seen.path.starts_with("/v1/models") {
        return ok(&json!({ "data": [{ "id": "claude-neuf" }, { "id": "claude-ancien" }] }));
    }
    ok(
        &json!({ "content": [{ "type": "text", "text": "Bon" }, { "type": "text", "text": "jour" }] }),
    )
}

#[test]
fn anthropic_is_tried_by_listing_its_models_with_the_key_as_bearer() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, anthropic)?;
    let probe = runtime.block_on(Anthropic::new(&web.base, key()).probe())?;
    assert!(probe.said.contains("2 modèles"), "{}", probe.said);
    let seen = web.seen();
    assert_eq!(
        (seen[0].method.as_str(), seen[0].path.as_str()),
        ("GET", "/v1/models?limit=100")
    );
    assert_eq!(seen[0].headers["authorization"], format!("Bearer {KEY}"));
    assert_eq!(seen[0].headers["anthropic-version"], "2026-10-21");
    assert!(!seen[0].headers.contains_key("x-api-key"));
    Ok(())
}

/// La mutation qu'il tue : un identifiant de modèle écrit en dur, qui
/// vieillit, au lieu du plus récent que la clé ouvre.
#[test]
fn anthropic_writes_with_the_newest_model_when_none_is_asked() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, anthropic)?;
    let ask = TextAsk {
        prompt: "Une accroche".into(),
        system: "Ton sec.".into(),
        ..TextAsk::default()
    };
    let text = runtime.block_on(Anthropic::new(&web.base, key()).text(&ask))?;
    assert_eq!(text, "Bonjour");
    let sent = web.seen()[1].json();
    assert_eq!(sent["model"], "claude-neuf");
    assert_eq!(sent["system"], "Ton sec.");
    assert_eq!(sent["messages"][0]["content"], "Une accroche");
    assert!(sent.get("temperature").is_none());
    Ok(())
}

/// LE CRITÈRE : une clé refusée se dit sans montrer la clé, même quand le
/// service la recopie dans son message.
#[test]
fn a_refused_key_is_told_without_the_key() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| {
        let said = json!({ "error": { "code": "invalid_api_key", "message": format!("Incorrect API key provided: {KEY}") } });
        (401, "application/json", said.to_string().into_bytes())
    })?;
    let error = runtime.block_on(OpenAi::new(&web.base, key()).probe());
    assert_eq!(error, Err(ProviderError::KeyRefused));
    let told = format!("{error:?} {}", ProviderError::KeyRefused);
    assert!(!told.contains(KEY), "{told}");
    Ok(())
}

#[test]
fn an_exhausted_credit_is_told_apart_from_too_many_requests() -> TestResult {
    let runtime = runtime()?;
    let quota = Web::start(&runtime, |_| {
        let said =
            json!({ "error": { "code": "insufficient_quota", "message": "plus de crédit" } });
        (429, "application/json", said.to_string().into_bytes())
    })?;
    let busy = Web::start(&runtime, |_| {
        let said = json!({ "error": { "code": "rate_limit_exceeded", "message": "doucement" } });
        (429, "application/json", said.to_string().into_bytes())
    })?;
    let ask = TextAsk::default();
    let quota = runtime.block_on(OpenAi::new(&quota.base, key()).text(&ask));
    let busy = runtime.block_on(OpenAi::new(&busy.base, key()).text(&ask));
    assert_eq!(quota, Err(ProviderError::Quota));
    assert_eq!(busy, Err(ProviderError::Throttled));
    Ok(())
}

#[test]
fn an_unreachable_service_is_told_as_such() -> TestResult {
    let runtime = runtime()?;
    // Un port pris puis rendu : personne n'y écoute plus.
    let base = {
        let listener = std::net::TcpListener::bind("127.0.0.1:0")?;
        format!("http://{}", listener.local_addr()?)
    };
    let error = runtime.block_on(Anthropic::new(&base, key()).probe());
    assert!(
        matches!(error, Err(ProviderError::Unreachable(_))),
        "{error:?}"
    );
    Ok(())
}

#[test]
fn openai_writes_from_the_output_text_parts() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| {
        ok(&json!({ "output": [
            { "type": "reasoning", "content": [] },
            { "type": "message", "content": [{ "type": "output_text", "text": "Titre" }] },
        ] }))
    })?;
    let ask = TextAsk {
        prompt: "Un titre".into(),
        ..TextAsk::default()
    };
    let text = runtime.block_on(OpenAi::new(&web.base, key()).text(&ask))?;
    assert_eq!(text, "Titre");
    let seen = &web.seen()[0];
    assert_eq!(seen.path, "/v1/responses");
    assert_eq!(seen.json()["input"], "Un titre");
    assert!(seen.headers["content-type"].starts_with("application/json"));
    Ok(())
}

fn sound(kind: Capability, voice: Option<&str>, millis: Option<u32>) -> SoundAsk {
    SoundAsk {
        kind,
        prompt: "un whoosh court".into(),
        voice: voice.map(str::to_owned),
        millis,
        reference: None,
    }
}

#[test]
fn openai_speech_renders_the_audio_file_itself() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| (200, "audio/mpeg", b"ID3-son".to_vec()))?;
    let ask = sound(Capability::Voice, Some("nova"), None);
    let media = runtime.block_on(OpenAi::new(&web.base, key()).sound(&ask))?;
    assert_eq!(media.bytes, b"ID3-son");
    let sent = web.seen()[0].json();
    assert_eq!(
        (sent["voice"].as_str(), sent["input"].as_str()),
        (Some("nova"), Some("un whoosh court"))
    );
    Ok(())
}

#[test]
fn elevenlabs_sends_an_effect_in_seconds_and_music_in_milliseconds() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| (200, "audio/mpeg", b"ID3".to_vec()))?;
    let eleven = ElevenLabs::new(&web.base, key());
    runtime.block_on(eleven.sound(&sound(Capability::Effect, None, Some(1500))))?;
    runtime.block_on(eleven.sound(&sound(Capability::Music, None, Some(30_000))))?;
    let seen = web.seen();
    assert_eq!(seen[0].path, "/v1/sound-generation");
    assert_eq!(seen[0].json()["duration_seconds"], 1.5);
    assert_eq!(seen[1].path, "/v1/music");
    assert_eq!(seen[1].json()["music_length_ms"], 30_000);
    assert_eq!(seen[0].headers["xi-api-key"], KEY);
    assert!(!seen[0].headers.contains_key("authorization"));
    Ok(())
}

#[test]
fn an_elevenlabs_voice_without_a_voice_is_refused_before_sending() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| (200, "audio/mpeg", Vec::new()))?;
    let said = runtime.block_on(ElevenLabs::new(&web.base, key()).sound(&sound(
        Capability::Voice,
        None,
        None,
    )));
    assert!(
        matches!(said, Err(ProviderError::Incomplete(_))),
        "{said:?}"
    );
    assert!(web.seen().is_empty());
    Ok(())
}

/// `ElevenLabs` dit un crédit épuisé sous un 401 : ce n'est pas la clé.
#[test]
fn an_elevenlabs_quota_under_a_401_is_a_quota() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| {
        let said =
            json!({ "detail": { "status": "quota_exceeded", "message": "plus de crédits" } });
        (401, "application/json", said.to_string().into_bytes())
    })?;
    let said = runtime.block_on(ElevenLabs::new(&web.base, key()).probe());
    assert_eq!(said, Err(ProviderError::Quota));
    Ok(())
}

#[test]
fn elevenlabs_is_tried_by_reading_the_account() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| {
        ok(
            &json!({ "subscription": { "tier": "creator", "character_count": 12, "character_limit": 100 } }),
        )
    })?;
    let probe = runtime.block_on(ElevenLabs::new(&web.base, key()).probe())?;
    assert_eq!(
        probe.said,
        "abonnement creator, 12 caractères utilisés sur 100"
    );
    assert_eq!(web.seen()[0].path, "/v1/user");
    Ok(())
}

#[test]
fn another_refusal_keeps_what_the_service_says_without_the_key() -> TestResult {
    let runtime = runtime()?;
    let web = Web::start(&runtime, |_| {
        let said = json!({ "type": "error", "error": { "type": "invalid_request_error", "message": format!("model unknown for {KEY}") } });
        (400, "application/json", said.to_string().into_bytes())
    })?;
    let said = runtime.block_on(Anthropic::new(&web.base, key()).probe());
    let Err(ProviderError::Refused { status, said }) = said else {
        return Err(format!("{said:?}").into());
    };
    assert_eq!((status, said.as_str()), (400, "model unknown for [masqué]"));
    Ok(())
}
