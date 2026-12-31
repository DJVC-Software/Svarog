//! Ce que l'adaptateur rend quand le service répond comme il doit, et ce
//! que le journal en garde : le chemin, jamais la clé.

use std::num::{NonZeroU8, NonZeroU32};
use std::sync::Arc;

use svarog_timeline::Timecode;
use wiremock::matchers::{method, path, query_param};
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::http::journal::Journal;
use crate::language::LanguageTag;
use crate::synth::{Cost, CostUnit, Synthesizer};
use crate::synth_request::{AudioFormat, AudioSpec};
use crate::voice::{Gender, Provider, Voice, VoiceId};

use super::{
    API_KEY, TestResult, VOICE, fake_wav, output_dir, request, synthesizer, tts_mock, wav_reply,
};

/// `GET /v1/voices` pour `lang`, avec la clé dans l'URL, qui répond `body`.
async fn voices_mock(server: &MockServer, lang: &str, body: &str) {
    Mock::given(method("GET"))
        .and(path("/v1/voices"))
        .and(query_param("languageCode", lang))
        .and(query_param("key", API_KEY))
        .respond_with(ResponseTemplate::new(200).set_body_raw(body.to_owned(), "application/json"))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn voices_renders_the_catalogue_for_a_language_and_its_refinements() -> TestResult {
    let server = MockServer::start().await;
    voices_mock(
        &server,
        "sr",
        r#"{"voices":[
            {"languageCodes":["sr-RS"],"name":"sr-RS-Standard-A","ssmlGender":"FEMALE",
             "naturalSampleRateHertz":24000},
            {"languageCodes":["sr-RS"],"name":"sr-RS-Wavenet-B","ssmlGender":"MALE"},
            {"languageCodes":["hr-HR"],"name":"hr-HR-Standard-A","ssmlGender":"FEMALE"}
        ]}"#,
    )
    .await;
    let synth = synthesizer(&server, output_dir("voices"))?;
    assert_eq!(
        synth.voices(&LanguageTag::parse("sr")?)?,
        vec![
            Voice {
                id: VoiceId::new("sr-RS-Standard-A"),
                name: "sr-RS-Standard-A".to_owned(),
                language: LanguageTag::parse("sr-RS")?,
                gender: Some(Gender::Female),
                provider: Provider::GoogleTts,
            },
            Voice {
                id: VoiceId::new("sr-RS-Wavenet-B"),
                name: "sr-RS-Wavenet-B".to_owned(),
                language: LanguageTag::parse("sr-RS")?,
                gender: Some(Gender::Male),
                provider: Provider::GoogleTts,
            },
        ]
    );
    Ok(())
}

#[tokio::test]
async fn voices_is_empty_when_the_service_has_none_or_none_that_fits() -> TestResult {
    let server = MockServer::start().await;
    voices_mock(&server, "sr-Latn", "{}").await;
    voices_mock(
        &server,
        "sr-Cyrl",
        r#"{"voices":[{"languageCodes":["sr-RS"],"name":"sr-RS-Standard-A"}]}"#,
    )
    .await;
    let synth = synthesizer(&server, output_dir("no-voice"))?;
    assert!(synth.voices(&LanguageTag::parse("sr-Latn")?)?.is_empty());
    assert!(synth.voices(&LanguageTag::parse("sr-Cyrl")?)?.is_empty());
    Ok(())
}

#[tokio::test]
async fn synthesize_writes_the_wav_and_counts_the_characters() -> TestResult {
    let server = MockServer::start().await;
    tts_mock()
        .respond_with(wav_reply(9_600))
        .expect(1)
        .mount(&server)
        .await;
    let dir = output_dir("synthesize");
    let synth = synthesizer(&server, dir.clone())?;
    let out = synth.synthesize(request("Добар дан")?)?;
    assert!(out.path.starts_with(&dir), "{}", out.path.display());
    assert_eq!(
        out.path.extension().and_then(|ext| ext.to_str()),
        Some("wav")
    );
    assert_eq!(std::fs::read(&out.path)?, fake_wav(9_600));
    assert_eq!(
        out.spec,
        AudioSpec {
            sample_rate: NonZeroU32::try_from(48_000)?,
            channels: NonZeroU8::MIN,
            format: AudioFormat::Wav,
        }
    );
    assert_eq!(out.duration, Timecode::new(1, 5)?);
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
async fn the_journal_names_the_path_of_the_request_but_never_the_key() -> TestResult {
    let server = MockServer::start().await;
    tts_mock().respond_with(wav_reply(480)).mount(&server).await;
    let dir = output_dir("journal");
    let synth = synthesizer(&server, dir.clone())?;
    let req = request("Добар дан")?;
    let (out, lines) = Journal::capture(|| synth.synthesize(req));
    assert_eq!(out?.duration, Timecode::new(1, 100)?);
    assert!(lines.contains(r#"path="/v1/text:synthesize""#), "{lines}");
    assert!(lines.contains("status=200"), "{lines}");
    assert!(!lines.contains(API_KEY), "{lines}");
    assert!(!lines.contains("key="), "{lines}");
    assert!(!format!("{synth:?}").contains(API_KEY));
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
        .respond_with(wav_reply(4_800))
        .expect(1)
        .mount(&server)
        .await;
    let dir = output_dir("retry");
    let synth = synthesizer(&server, dir.clone())?;
    let out = synth.synthesize(request("Добар дан")?)?;
    assert_eq!(out.duration, Timecode::new(1, 10)?);
    std::fs::remove_dir_all(dir)?;
    Ok(())
}

#[tokio::test]
async fn the_port_is_usable_from_spawn_blocking_as_the_server_will() -> TestResult {
    let server = MockServer::start().await;
    tts_mock().respond_with(wav_reply(48)).mount(&server).await;
    let dir = output_dir("blocking");
    let synth: Arc<dyn Synthesizer> = Arc::new(synthesizer(&server, dir.clone())?);
    let req = request("Добар дан")?;
    let out = tokio::task::spawn_blocking(move || synth.synthesize(req)).await??;
    assert_eq!(out.duration, Timecode::new(1, 1000)?);
    assert_eq!(
        out.path
            .file_name()
            .and_then(|name| name.to_str())
            .map(|name| name.starts_with(VOICE)),
        Some(true)
    );
    std::fs::remove_dir_all(dir)?;
    Ok(())
}
