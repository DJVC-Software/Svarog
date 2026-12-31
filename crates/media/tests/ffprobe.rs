//! La sonde ffprobe sur les six fixtures de `just fixtures`
//! (docs/INGENIERIE.md § 3.5) : durées, flux, fichier corrompu, fichier
//! absent. Les valeurs attendues sont celles du tableau en tête de
//! `scripts/fixtures.sh`, pas celles que la sonde lit.
//!
//! Sans `ffprobe` sur le poste, il n'y a rien à sonder et les tests rendent
//! `Ok(())` ; avec `ffprobe` mais sans fixtures, ils échouent en disant quoi
//! lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{Error, FfprobeProber, MediaInfo, Prober, Stream};
use svarog_timeline::{FrameRate, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les fixtures sont à 25 i/s : une trame vaut 40 ms.
const FRAME: (i64, u32) = (1, 25);

// Oracle indépendant de l'adaptateur : le système résout `ffprobe` sur le
// `PATH`, ou ne le trouve pas.
fn ffprobe_installed() -> bool {
    process::Command::new("ffprobe")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// `None` : pas de ffprobe sur ce poste, rien à sonder.
fn prober() -> Result<Option<(FfprobeProber, PathBuf)>, Box<dyn StdError>> {
    if !ffprobe_installed() {
        return Ok(None);
    }
    let dir = fixtures_dir();
    if !dir.join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    Ok(Some((prober, dir)))
}

fn probe(name: &str) -> Result<Option<MediaInfo>, Box<dyn StdError>> {
    let Some((prober, dir)) = prober()? else {
        return Ok(None);
    };
    Ok(Some(prober.probe(&dir.join(name))?))
}

/// `|actual − seconds| ≤ 1 trame`, à 25 i/s.
fn within_a_frame(actual: Timecode, seconds: i64) -> Result<bool, Box<dyn StdError>> {
    let frame = Timecode::new(FRAME.0, FRAME.1)?;
    let gap = actual.checked_sub(Timecode::new(seconds, 1)?)?;
    Ok(gap <= frame && gap >= Timecode::new(-FRAME.0, FRAME.1)?)
}

fn assert_duration(info: &MediaInfo, seconds: i64) -> TestResult {
    assert!(
        within_a_frame(info.duration, seconds)?,
        "durée {:?} s, attendu {seconds} s à une trame près",
        info.duration
    );
    Ok(())
}

/// Le flux vidéo attendu, sans regarder les étiquettes de couleur, que
/// libx264 écrit ou non selon la version.
fn assert_video(stream: &Stream, width: u32, height: u32) -> TestResult {
    let Stream::Video {
        codec,
        width: w,
        height: h,
        frame_rate,
        pixel_format,
        ..
    } = stream
    else {
        return Err(format!("attendu un flux vidéo, obtenu {stream:?}").into());
    };
    assert_eq!(codec, "h264");
    assert_eq!((*w, *h), (width, height));
    assert_eq!(*frame_rate, FrameRate::FPS_25);
    assert_eq!(pixel_format, "yuv420p");
    Ok(())
}

/// Le `sine` encodé en AAC : mono, 48 kHz. La langue dépend de la fixture,
/// elle se vérifie à part.
fn assert_aac_mono(stream: &Stream) {
    assert!(
        matches!(stream, Stream::Audio { .. }),
        "flux audio attendu, obtenu {stream:?}"
    );
    if let Stream::Audio {
        codec,
        sample_rate,
        channels,
        layout,
        ..
    } = stream
    {
        assert_eq!(
            (codec.as_str(), *sample_rate, *channels),
            ("aac", 48_000, 1)
        );
        assert_eq!(layout.as_deref(), Some("mono"));
    }
}

#[test]
fn the_1080p_fixture_lasts_10s_with_h264_at_25fps_and_aac_mono() -> TestResult {
    let Some(info) = probe("testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    assert!(info.container.contains("mp4"), "{}", info.container);
    assert_duration(&info, 10)?;
    assert_eq!(info.streams.len(), 2, "{:?}", info.streams);
    assert_video(&info.streams[0], 1920, 1080)?;
    assert_aac_mono(&info.streams[1]);
    Ok(())
}

#[test]
fn the_4k_fixture_lasts_5s_at_3840x2160() -> TestResult {
    let Some(info) = probe("testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    assert_duration(&info, 5)?;
    assert_eq!(info.streams.len(), 2, "{:?}", info.streams);
    assert_video(&info.streams[0], 3840, 2160)?;
    assert_aac_mono(&info.streams[1]);
    Ok(())
}

#[test]
fn the_wav_fixture_is_one_pcm_s16le_mono_stream_at_48khz_for_10s() -> TestResult {
    let Some(info) = probe("sine-440-10s.wav")? else {
        return Ok(());
    };
    assert_eq!(info.container, "wav");
    assert_duration(&info, 10)?;
    // La disposition des canaux d'un WAV mono n'est pas écrite par toutes
    // les versions de ffprobe : on ne la regarde pas.
    let [
        Stream::Audio {
            codec,
            sample_rate,
            channels,
            ..
        },
    ] = info.streams.as_slice()
    else {
        return Err(format!("attendu un seul flux audio, obtenu {:?}", info.streams).into());
    };
    assert_eq!(codec, "pcm_s16le");
    assert_eq!(*sample_rate, 48_000);
    assert_eq!(*channels, 1);
    Ok(())
}

#[test]
fn the_720p_fixture_has_a_video_stream_and_no_audio() -> TestResult {
    let Some(info) = probe("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    assert_duration(&info, 5)?;
    assert_eq!(info.streams.len(), 1, "{:?}", info.streams);
    assert_video(&info.streams[0], 1280, 720)?;
    Ok(())
}

#[test]
fn the_two_audio_fixture_keeps_both_audio_streams_in_container_order() -> TestResult {
    let Some(info) = probe("testsrc-2audio-5s.mp4")? else {
        return Ok(());
    };
    assert_duration(&info, 5)?;
    assert_eq!(info.streams.len(), 3, "{:?}", info.streams);
    assert_video(&info.streams[0], 1280, 720)?;
    assert_aac_mono(&info.streams[1]);
    assert_aac_mono(&info.streams[2]);
    let languages: Vec<Option<&str>> = info.streams[1..]
        .iter()
        .map(|stream| match stream {
            Stream::Audio { language, .. } => language.as_deref(),
            _ => None,
        })
        .collect();
    assert_eq!(languages, [Some("fra"), Some("srp")]);
    Ok(())
}

#[test]
fn a_truncated_mp4_is_unreadable_and_quotes_the_end_of_ffprobe_stderr() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let path = dir.join("corrupt.mp4");
    match prober.probe(&path) {
        Err(Error::Unreadable {
            path: reported,
            source,
        }) => {
            assert_eq!(reported, path);
            let detail = source.to_string();
            assert!(detail.len() <= 200, "{} octets : {detail}", detail.len());
            // Dernière ligne de ffprobe sur un moov absent, quelle que soit
            // la version ; la ligne `moov atom not found` qui la précède peut
            // sortir des 200 octets quand le chemin est long.
            assert!(
                detail.contains("Invalid data found when processing input"),
                "{detail}"
            );
        }
        other => return Err(format!("attendu Unreadable, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_missing_file_is_not_found_without_launching_ffprobe() -> TestResult {
    let Some((prober, dir)) = prober()? else {
        return Ok(());
    };
    let path = dir.join("nonexistent.mp4");
    match prober.probe(&path) {
        Err(Error::NotFound { path: reported }) => assert_eq!(reported, path),
        other => return Err(format!("attendu NotFound, obtenu {other:?}").into()),
    }
    Ok(())
}

#[test]
fn a_zero_timeout_kills_ffprobe_and_reports_timeout() -> TestResult {
    let Some((_, dir)) = prober()? else {
        return Ok(());
    };
    let path = dir.join("testsrc-4k-5s.mp4");
    let hasty = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::ZERO);
    match hasty.probe(&path) {
        Err(Error::Timeout { path: reported }) => assert_eq!(reported, path),
        other => return Err(format!("attendu Timeout, obtenu {other:?}").into()),
    }
    Ok(())
}
