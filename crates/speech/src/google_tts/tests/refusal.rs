//! Ce que l'adaptateur fait des refus du service, et que la clé n'en
//! sort jamais — même quand le service la répète.

use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::error::Error;
use crate::http::journal::Journal;
use crate::synth::Synthesizer;
use crate::voice::Provider;

use super::{API_KEY, TestResult, output_dir, request, synthesizer, tts_mock, wav_reply};

#[tokio::test]
async fn three_rate_limits_in_a_row_give_up() -> TestResult {
    let server = MockServer::start().await;
    tts_mock()
        .respond_with(ResponseTemplate::new(429).insert_header("retry-after", "0"))
        .expect(3)
        .mount(&server)
        .await;
    let synth = synthesizer(&server, output_dir("give-up"))?;
    assert_eq!(
        synth.synthesize(request("Добар дан")?),
        Err(Error::RateLimited {
            provider: Provider::GoogleTts,
            attempts: 3
        })
    );
    Ok(())
}

#[tokio::test]
async fn a_refused_key_names_no_key_in_the_error_nor_in_the_journal() -> TestResult {
    for status in [401, 403] {
        let server = MockServer::start().await;
        Mock::given(method("POST"))
            .respond_with(ResponseTemplate::new(status).set_body_raw(
                format!(
                    r#"{{"error":{{"code":{status},"message":"Request had invalid authentication credentials: {API_KEY}","status":"UNAUTHENTICATED"}}}}"#
                ),
                "application/json",
            ))
            .expect(1)
            .mount(&server)
            .await;
        let synth = synthesizer(&server, output_dir("unauthorized"))?;
        let req = request("Добар дан")?;
        let (refused, lines) = Journal::capture(|| synth.synthesize(req));
        assert_eq!(
            refused,
            Err(Error::Unauthorized {
                provider: Provider::GoogleTts
            })
        );
        let shown = format!(
            "{refused:?} {}",
            refused
                .as_ref()
                .err()
                .map_or_else(String::new, ToString::to_string)
        );
        assert!(!shown.contains(API_KEY), "{shown}");
        assert!(!shown.contains("UNAUTHENTICATED"), "{shown}");
        assert!(lines.contains(&format!("status={status}")), "{lines}");
        assert!(!lines.contains(API_KEY), "{lines}");
        assert!(!lines.contains("key="), "{lines}");
    }
    Ok(())
}

#[tokio::test]
async fn a_refusal_carries_the_status_and_the_message_of_the_service() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(400).set_body_raw(
            r#"{"error":{"code":400,"message":"API key not valid. Please pass a valid API key.","status":"INVALID_ARGUMENT"}}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let synth = synthesizer(&server, output_dir("refused"))?;
    let refused = synth.synthesize(request("Добар дан")?);
    assert_eq!(
        refused,
        Err(Error::ServiceRefused {
            provider: Provider::GoogleTts,
            status: 400,
            detail: "API key not valid. Please pass a valid API key.".to_owned()
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("GoogleTts : HTTP 400, API key not valid. Please pass a valid API key.".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn a_refusal_that_repeats_the_requested_url_is_scrubbed_of_the_key() -> TestResult {
    let server = MockServer::start().await;
    // Un mandataire ou une page d'erreur cite l'URL demandée, clé comprise.
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(502).set_body_raw(
            format!("<html>The requested URL /v1/text:synthesize?key={API_KEY} could not be retrieved</html>"),
            "text/html",
        ))
        .mount(&server)
        .await;
    let synth = synthesizer(&server, output_dir("proxy"))?;
    let refused = synth.synthesize(request("Добар дан")?);
    assert_eq!(
        refused,
        Err(Error::ServiceRefused {
            provider: Provider::GoogleTts,
            status: 502,
            detail: "<html>The requested URL /v1/text:synthesize?key=[masqué] could not be retrieved</html>".to_owned()
        })
    );
    Ok(())
}

#[tokio::test]
async fn a_reply_above_the_cap_is_dropped_and_no_file_is_written() -> TestResult {
    let server = MockServer::start().await;
    // 64 Kio de plafond dans les tests : 30 000 échantillons font 60 044
    // octets de WAV, un tiers de plus en base64.
    tts_mock()
        .respond_with(wav_reply(30_000))
        .mount(&server)
        .await;
    let dir = output_dir("cap");
    let synth = synthesizer(&server, dir.clone())?;
    assert_eq!(
        synth.synthesize(request("Добар дан")?),
        Err(Error::ResponseTooLarge {
            provider: Provider::GoogleTts,
            max: 64 * 1024
        })
    );
    assert!(!dir.exists());
    Ok(())
}

#[tokio::test]
async fn a_body_that_is_not_a_wav_leaves_no_file() -> TestResult {
    let server = MockServer::start().await;
    tts_mock()
        .respond_with(
            ResponseTemplate::new(200)
                .set_body_raw(r#"{"audioContent":"SUQzBAAAAAAAAA=="}"#, "application/json"),
        )
        .mount(&server)
        .await;
    let dir = output_dir("not-wav");
    let synth = synthesizer(&server, dir.clone())?;
    assert_eq!(
        synth.synthesize(request("Добар дан")?),
        Err(Error::UnexpectedResponse {
            provider: Provider::GoogleTts,
            detail: "le corps n'est pas un WAV".to_owned()
        })
    );
    assert!(!dir.exists());
    Ok(())
}
