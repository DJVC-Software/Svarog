//! La mesure d'un mix rendu (SV-450) par le vrai ffmpeg, sur un son que le
//! test génère par `ffmpeg -f lavfi` : deux secondes d'un sinus à
//! −18 dBFS, poussé de 18 dB entre 1,0 et 1,2 s. Les tranches de 100 ms
//! de cette poussée dépassent −1 dBTP, les autres restent vers −18.
//!
//! Sans ffmpeg sur le poste, rien à mesurer : le test rend `Ok(())`, sauf
//! sous `SVAROG_REQUIRE_FFMPEG`, où ce saut est une erreur.

use std::error::Error as StdError;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

use svarog_media::FfmpegLoudnessMeter;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le son du test, écrit en WAV dans un dossier à lui ; `None` sans
/// ffmpeg, quand c'est permis.
fn burst() -> Result<Option<PathBuf>, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-media-mix-{}", process::id()));
    std::fs::create_dir_all(&dir)?;
    let out = dir.join("mix.wav");
    let status = process::Command::new("ffmpeg")
        .args([
            "-hide_banner",
            "-loglevel",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
        ])
        .arg("sine=frequency=440:sample_rate=48000:duration=2")
        .args(["-af", "volume=enable='between(t,1,1.2)':volume=8"])
        .arg(&out)
        .status();
    match status {
        Ok(status) if status.success() => Ok(Some(out)),
        Ok(status) => Err(format!("génération : ffmpeg terminé avec {status}").into()),
        Err(_) if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() => {
            Err("ffmpeg absent, et SVAROG_REQUIRE_FFMPEG est posée".into())
        }
        Err(_) => Ok(None),
    }
}

#[test]
fn the_frames_of_a_burst_read_over_the_ceiling_and_the_rest_under_it() -> TestResult {
    let Some(input) = burst()? else {
        return Ok(());
    };
    let meter = FfmpegLoudnessMeter::new(PathBuf::from("ffmpeg"), Duration::from_secs(60));
    let levels = meter.measure_mix(&input)?;
    assert_eq!(levels.frame_peaks.len(), 20);
    let over: Vec<usize> = (0..levels.frame_peaks.len())
        .filter(|rank| levels.frame_peaks[*rank].is_some_and(|peak| peak > -10))
        .collect();
    // La poussée finit à 1,2 s pile, échantillon compris, et le filtre de
    // la crête vraie la prolonge de quelques échantillons : la tranche qui
    // suit peut la porter encore.
    assert_eq!(over.first(), Some(&10));
    assert!(over.len() >= 2 && over.last().is_some_and(|last| *last <= 12));
    assert!(levels.frame_peaks[0].is_some_and(|peak| (-190..=-170).contains(&peak)));
    assert!((-200..=-100).contains(&levels.integrated));
    std::fs::remove_dir_all(input.parent().ok_or("dossier")?)?;
    Ok(())
}
