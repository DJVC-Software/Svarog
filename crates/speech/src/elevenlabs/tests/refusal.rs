//! Ce que l'adaptateur fait des refus du service, et que la clé n'en
//! sort jamais.

use wiremock::matchers::method;
use wiremock::{Mock, MockServer, ResponseTemplate};

use crate::error::Error;
use crate::http::journal::Journal;
use crate::synth::Synthesizer;
use crate::voice::Provider;

use super::{API_KEY, TestResult, mp3_reply, output_dir, request, synthesizer, tts_mock};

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
            provider: Provider::ElevenLabs,
            attempts: 3
        })
    );
    Ok(())
}

#[tokio::test]
async fn an_unauthorized_reply_names_no_key_in_the_error_nor_in_the_journal() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(401).set_body_raw(
            r#"{"detail":{"status":"invalid_api_key","message":"Invalid API key"}}"#,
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
            provider: Provider::ElevenLabs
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
    assert!(!shown.contains("Invalid API key"), "{shown}");
    assert!(lines.contains("status=401"), "{lines}");
    assert!(!lines.contains(API_KEY), "{lines}");
    assert!(!format!("{synth:?}").contains(API_KEY));
    Ok(())
}

#[tokio::test]
async fn a_refusal_carries_the_status_and_the_message_of_the_service() -> TestResult {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .respond_with(ResponseTemplate::new(422).set_body_raw(
            r#"{"detail":[{"loc":["body","text"],"msg":"field required","type":"value_error"}]}"#,
            "application/json",
        ))
        .mount(&server)
        .await;
    let synth = synthesizer(&server, output_dir("refused"))?;
    let refused = synth.synthesize(request("Добар дан")?);
    assert_eq!(
        refused,
        Err(Error::ServiceRefused {
            provider: Provider::ElevenLabs,
            status: 422,
            detail: "field required".to_owned()
        })
    );
    assert_eq!(
        refused.map_err(|error| error.to_string()),
        Err("ElevenLabs : HTTP 422, field required".to_owned())
    );
    Ok(())
}

#[tokio::test]
async fn a_reply_above_the_cap_is_dropped_and_no_file_is_written() -> TestResult {
    let server = MockServer::start().await;
    // 8 Kio de plafond dans les tests : vingt trames en font 8 340.
    tts_mock().respond_with(mp3_reply(20)).mount(&server).await;
    let dir = output_dir("cap");
    let synth = synthesizer(&server, dir.clone())?;
    assert_eq!(
        synth.synthesize(request("Добар дан")?),
        Err(Error::ResponseTooLarge {
            provider: Provider::ElevenLabs,
            max: 8 * 1024
        })
    );
    assert!(!dir.exists());
    Ok(())
}

#[tokio::test]
async fn a_body_that_is_not_mp3_leaves_no_file() -> TestResult {
    let server = MockServer::start().await;
    tts_mock()
        .respond_with(
            ResponseTemplate::new(200).set_body_raw(r#"{"audio":"nope"}"#, "application/json"),
        )
        .mount(&server)
        .await;
    let dir = output_dir("not-mp3");
    let synth = synthesizer(&server, dir.clone())?;
    assert_eq!(
        synth.synthesize(request("Добар дан")?),
        Err(Error::UnexpectedResponse {
            provider: Provider::ElevenLabs,
            detail: "le corps n'est pas un flux MP3".to_owned()
        })
    );
    assert!(!dir.exists());
    Ok(())
}
