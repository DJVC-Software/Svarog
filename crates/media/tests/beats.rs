//! Le rythme d'une musique à tempo connu, par le vrai ffmpeg (SV-432) :
//! des clics générés par `lavfi` (`aevalsrc`), encodés en AAC dans un
//! MP4 comme une musique de montage, puis analysés.
//!
//! Le tempo est jugé à ±1 BPM et chaque temps à ±1 trame à 24 i/s, ce que
//! le ticket exige ; les clics accentués d'une mesure sur quatre font les
//! temps forts.
//!
//! Sans `ffmpeg` sur le poste, rien n'est lu et le test rend `Ok(())` —
//! sauf sous `SVAROG_REQUIRE_FFMPEG`, où ce saut est une erreur.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{AudioSource, FfmpegBeatTracker, FfprobeProber, MediaIndex};
use svarog_timeline::{IdGen, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les clics : 1 kHz qui s'éteint en 5 ms, toutes les 0,5 s depuis
/// 0,25 s (120 BPM), le premier de chaque mesure de deux secondes plus fort.
const CLICKS: &str = "aevalsrc=exprs='(0.3+0.6*lt(mod(t-0.25\\,2)\\,0.5))*sin(2*PI*1000*t)\
*exp(-mod(t-0.25\\,0.5)/0.005)*gte(t\\,0.25)':s=48000:d=20";

fn generated(dir: &Path) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    let output = dir.join("clics-120.mp4");
    let status = process::Command::new("ffmpeg")
        .args([
            "-v", "error", "-y", "-f", "lavfi", "-i", CLICKS, "-c:a", "aac",
        ])
        .arg(&output)
        .status();
    match status {
        Ok(status) if status.success() => Ok(Some(output)),
        Ok(status) => Err(format!("ffmpeg a refusé les clics : {status}").into()),
        Err(_) if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() => {
            Err("ffmpeg absent, et SVAROG_REQUIRE_FFMPEG est posée".into())
        }
        Err(_) => Ok(None),
    }
}

/// `at` en secondes, pour comparer seulement.
#[expect(clippy::cast_precision_loss, reason = "des instants de test")]
fn seconds(at: Timecode) -> f64 {
    at.num() as f64 / f64::from(at.den().get())
}

#[test]
fn clicks_at_120_bpm_are_read_at_120_bpm_each_beat_within_a_frame() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-media-beats-it-{}", process::id()));
    fs::create_dir_all(&dir)?;
    let Some(path) = generated(&dir)? else {
        return Ok(());
    };
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), &path)?;
    let entry = index.entry(id).ok_or("média absent de l'index")?;
    let tracker = FfmpegBeatTracker::new(PathBuf::from("ffmpeg"), Duration::from_secs(60));
    let beats = tracker.beats(AudioSource::from(entry))?;
    fs::remove_dir_all(&dir)?;

    let bpm = 60.0 / seconds(beats.period.ok_or("sans tempo")?);
    assert!((bpm - 120.0).abs() <= 1.0, "{bpm} BPM");
    let frame = 1.0 / 24.0;
    assert!(beats.beats.len() >= 38, "{} temps", beats.beats.len());
    for (rank, beat) in beats.beats.iter().enumerate() {
        let truth = 0.25 + 0.5 * f64::from(u32::try_from(rank)?);
        assert!(
            (seconds(*beat) - truth).abs() <= frame,
            "temps {rank} à {beat}, attendu {truth} s"
        );
    }
    let first_bar = seconds(*beats.bars.first().ok_or("sans temps fort")?);
    assert!(
        (first_bar - 0.25).abs() <= frame,
        "premier temps fort à {first_bar} s"
    );
    assert_eq!(beats.bars.len(), beats.beats.len().div_ceil(4));
    Ok(())
}
