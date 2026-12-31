//! Ce que l'adaptateur rend quand le service répond comme il doit.

use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

use svarog_timeline::Timecode;
use wiremock::matchers::{header, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::language::LanguageTag;
use crate::synth::{Cost, CostUnit, Synthesizer};
use crate::synth_request::{AudioFormat, AudioSpec};
use crate::voice::{Gender, Provider, Voice, VoiceId};

use super::{API_KEY, TestResult, fake_mp3, mp3_reply, output_dir, request, synthesizer, tts_mock};

#[tokio::test]
async fn voices_renders_the_catalogue_for_a_language_and_its_refinements() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/v1/voices"))
        .and(header("xi-api-key", API_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_raw(
            r#"{"voices":[
                {"voice_id":"a","name":"Ana","labels":{"gender":"female"},
                 "verified_languages":[{"language":"sr","locale":"sr-RS"}]},
                {"voice_id":"b","name":"Bora","labels":{"gender":"male","language":"sr"}},
                {"voice_id":"c","name":"Chloé","verified_languages":[{"language":"fr","locale":"fr-FR"}]}
            ]}"#,
            "application/json",
        ))
        .expect(2)
        .mount(&server)
        .await;
    let synth = synthesizer(&server, output_dir("voices"))?;
    let serbian = synth.voices(&LanguageTag::parse("sr")?)?;
    assert_eq!(
        serbian,
        vec![
            Voice {
                id: VoiceId::new("a"),
                name: "Ana".to_owned(),
                language: LanguageTag::parse("sr-RS")?,
                gender: Some(Gender::Female),
                provider: Provider::ElevenLabs,
            },
            Voice {
                id: VoiceId::new("b"),
                name: "Bora".to_owned(),
                language: LanguageTag::parse("sr")?,
                gender: Some(Gender::Male),
                provider: Provider::ElevenLabs,
            },
        ]
    );
    let latin = synth.voices(&LanguageTag::parse("sr-Latn")?)?;
    assert!(latin.is_empty(), "{latin:?}");
    Ok(())
}

#[tokio::test]
async fn synthesize_writes_the_mp3_and_reads_the_billed_characters() -> TestResult {
    let server = MockServer::start().await;
    tts_mock()
        .respond_with(mp3_reply(10))
        .expect(1)
        .mount(&server)
        .await;
    let dir = output_dir("synthesize");
    let synth = synthesizer(&server, dir.clone())?;
    let out = synth.synthesize(request("Добар дан")?)?;
    assert!(out.path.starts_with(&dir), "{}", out.path.display());
    assert_eq!(std::fs::read(&out.path)?, fake_mp3(10));
    assert_eq!(
        out.spec,
        AudioSpec {
            sample_rate: NonZeroU32::try_from(44_100)?,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Mp3,
        }
    );
    assert_eq!(out.duration, Timecode::new(11_520, 44_100)?);
    assert_eq!(
        out.cost,
        Some(Cost {
            units: 9,
            unit: CostUnit::Characters
        })
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn a_rate_limit_is_retried_after_the_announced_delay() -> TestResult {
    let server = MockServer::start().await;
    tts_mock()
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    tts_mock()
        .respond_with(mp3_reply(2))
        .expect(1)
        .mount(&server)
        .await;
    let dir = output_dir("retry");
    let synth = synthesizer(&server, dir.clone())?;
    let out = synth.synthesize(request("Добар дан")?)?;
    assert_eq!(out.duration, Timecode::new(2_304, 44_100)?);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn the_port_is_usable_from_spawn_blocking_as_the_server_will() -> TestResult {
    let server = MockServer::start().await;
    tts_mock().respond_with(mp3_reply(1)).mount(&server).await;
    let dir = output_dir("blocking");
    let synth: Arc<dyn Synthesizer> = Arc::new(synthesizer(&server, dir.clone())?);
    let req = request("Добар дан")?;
    let out = tokio::task::spawn_blocking(move || synth.synthesize(req)).await??;
    assert_eq!(out.duration, Timecode::new(1_152, 44_100)?);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
