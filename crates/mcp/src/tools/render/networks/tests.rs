//! Le relevé embarqué se lit, et chaque limite avertit au-delà d'elle,
//! pas en deçà.

use std::error::Error as StdError;

use svarog_render::OutputPreset;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

fn tiktok() -> Network {
    Network {
        preset: "tiktok".to_owned(),
        name: "TikTok".to_owned(),
        max_seconds: 180,
        max_bytes: Some(300_000_000),
    }
}

#[test]
fn the_embedded_survey_is_dated_and_names_the_three_vertical_presets() -> TestResult {
    let survey: Survey = serde_json::from_str(DATA)?;
    assert_eq!(
        survey.checked.len(),
        "2026-12-24".len(),
        "{}",
        survey.checked
    );
    let presets: Vec<&str> = survey.networks.iter().map(|n| n.preset.as_str()).collect();
    assert_eq!(presets, ["tiktok", "reels", "shorts"]);
    let raw: Value = serde_json::from_str(DATA)?;
    for network in raw["networks"].as_array().ok_or("pas de liste")? {
        let source = network["source"].as_str().ok_or("source absente")?;
        assert!(source.starts_with("https://"), "{source}");
    }
    Ok(())
}

#[test]
fn a_duration_past_the_limit_warns_with_both_durations_and_the_date() -> TestResult {
    let warned = too_long(&tiktok(), Timecode::new(181, 1)?, "2026-12-24").ok_or("rien")?;
    assert_eq!(warned["code"], "network_duration");
    assert_eq!(
        warned["message"],
        "00:03:01.000 au-delà de 00:03:00.000, la durée indicative de TikTok \
         (relevée le 2026-12-24)"
    );
    Ok(())
}

#[test]
fn a_duration_at_the_limit_does_not_warn() -> TestResult {
    assert_eq!(
        too_long(&tiktok(), Timecode::new(180, 1)?, "2026-12-24"),
        None
    );
    Ok(())
}

#[test]
fn the_size_is_estimated_from_the_nominal_rates_of_the_preset() -> TestResult {
    let social = OutputPreset::TikTok.encoding();
    // (10 000 + 128) kbit/s × 125 = 1 266 000 octets par seconde.
    assert_eq!(
        estimated_bytes(social, Timecode::new(3, 2)?),
        Some(1_899_000)
    );
    assert_eq!(
        estimated_bytes(OutputPreset::YouTube1080p.encoding(), Timecode::new(60, 1)?),
        None,
        "un CRF n'a pas de débit nominal"
    );
    Ok(())
}

#[test]
fn an_estimated_size_past_the_limit_warns_and_one_under_it_does_not() -> TestResult {
    let social = OutputPreset::TikTok.encoding();
    // 300 Mo à 1 266 000 octets par seconde : 236,9 s.
    let warned = too_big(&tiktok(), social, Timecode::new(237, 1)?, "2026-12-24");
    assert_eq!(
        warned.as_ref().map(|value| value["code"].clone()),
        Some(Value::from("network_size"))
    );
    assert_eq!(
        too_big(&tiktok(), social, Timecode::new(236, 1)?, "2026-12-24"),
        None
    );
    Ok(())
}
