//! Le master de la recette (SV-475) : un seul `audio_edit` `master_set`
//! avant le contrôle, et l'export relu par `ebur128`.

use std::path::Path;
use std::time::Duration;

use serde_json::json;
use svarog_media::{FfmpegBinaries, FfmpegLoudnessMeter};

use crate::agent::Agent;
use crate::client::TestResult;

/// Les étapes 6 et 7 : le master, puis le contrôle sous lui, qui ne
/// signale plus de sonie.
pub fn master_and_checks(agent: &mut Agent) -> TestResult {
    let master = json!({ "op": "master_set", "lufs": -14, "true_peak": -1 });
    agent.call("audio_edit", &master)?;
    let checks = json!({ "checks": true, "network": "tiktok" });
    let checked = agent.call("timeline_inspect", &checks)?;
    assert!(checked["integrated_lufs"].is_number(), "{checked}");
    let alerts = checked["alerts"].as_array().ok_or("alertes absentes")?;
    assert!(
        alerts.iter().all(|alert| !["music_not_ducked", "loudness"]
            .contains(&alert["code"].as_str().unwrap_or_default())),
        "le ducking par défaut tient le contrôle, le master la sonie : {checked}"
    );
    let advice = checked["advice"].as_array().ok_or("advice absent")?;
    let label = advice.iter().find(|tip| tip["code"] == "ai_label");
    assert_eq!(
        label.map(|tip| &tip["verdict"]),
        Some(&json!("review")),
        "la piste du rendu est synthétique : {checked}"
    );
    Ok(())
}

/// L'export à −14 LUFS à 0,5 LU près, crête vraie sous −1 dBTP (SV-475).
pub fn assert_mastered(binaries: &FfmpegBinaries, output: &Path) -> TestResult {
    let meter = FfmpegLoudnessMeter::new(binaries.ffmpeg().to_path_buf(), Duration::from_mins(1));
    let levels = meter.measure_mix(output)?;
    let peak = levels.true_peak().ok_or("crête absente")?;
    assert!((levels.integrated + 140).abs() <= 5, "{levels:?}");
    assert!(peak <= -10, "{levels:?}");
    Ok(())
}
