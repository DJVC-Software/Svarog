//! `svarog probe` sur le binaire réel, avec les six fixtures de
//! `just fixtures` (SV-170) : chaque fixture saine décrite sur stdout avec
//! le code 0, la tronquée rapportée avec le code 2 sans arrêter les autres,
//! `--json` une ligne par fichier, un fichier absent, ffmpeg absent.
//!
//! Sans `ffprobe` sur le poste, il n'y a rien à sonder et les tests qui
//! sondent rendent `Ok(())` ; avec `ffprobe` mais sans fixtures, ils
//! échouent en disant quoi lancer : la CI génère toujours les fixtures avant
//! de tester.

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;

use common::{json_error, svarog, text};

mod common;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les cinq fixtures que le moteur joue ; `corrupt.mp4` est la sixième.
const PLAYABLE: [&str; 5] = [
    "testsrc-1080p-10s.mp4",
    "testsrc-4k-5s.mp4",
    "sine-440-10s.wav",
    "testsrc-720p-noaudio-5s.mp4",
    "testsrc-2audio-5s.mp4",
];

// Oracle indépendant de `media` : le système résout `ffprobe` sur le
// `PATH`, ou ne le trouve pas.
fn ffprobe_installed() -> bool {
    process::Command::new("ffprobe")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

/// `None` : pas de ffprobe sur ce poste, rien à sonder. `FIXTURES_DIR`
/// est le réglage de `scripts/fixtures.sh` ; sinon `target/fixtures` à la
/// racine du workspace.
fn fixtures() -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffprobe_installed() {
        return Ok(None);
    }
    let dir = std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    );
    if !dir.join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    Ok(Some(dir))
}

fn arg(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

// Un fichier par test, dans le dossier temporaire du système.
fn temp_media(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("svarog-probe-{}-{name}", std::process::id()))
}

// En texte, un échec est une ligne `error: …` ; le journal, lui, ne
// commence jamais ainsi.
fn error_lines(stderr: &[u8]) -> Vec<String> {
    text(stderr)
        .lines()
        .filter(|line| line.starts_with("error: "))
        .map(str::to_owned)
        .collect()
}

fn json_lines(stdout: &[u8]) -> Result<Vec<serde_json::Value>, Box<dyn StdError>> {
    let text = text(stdout);
    let lines = text
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(lines)
}

#[test]
fn each_playable_fixture_is_described_on_stdout_with_code_zero() -> TestResult {
    let Some(dir) = fixtures()? else {
        return Ok(());
    };
    for name in PLAYABLE {
        let output = svarog(&["probe", &arg(&dir.join(name))])?;
        assert_eq!(output.status.code(), Some(0), "{name}");
        let stdout = text(&output.stdout);
        assert!(stdout.contains(name), "{name} :\n{stdout}");
        for label in ["fichier", "conteneur", "durée"] {
            assert!(
                stdout.contains(label),
                "{name} sans « {label} » :\n{stdout}"
            );
        }
        assert!(
            error_lines(&output.stderr).is_empty(),
            "{name} :\n{}",
            text(&output.stderr)
        );
    }
    Ok(())
}

#[test]
fn the_table_shows_the_streams_of_the_two_audio_fixture_with_their_languages() -> TestResult {
    let Some(dir) = fixtures()? else {
        return Ok(());
    };
    let output = svarog(&["probe", &arg(&dir.join("testsrc-2audio-5s.mp4"))])?;
    assert_eq!(output.status.code(), Some(0));
    let stdout = text(&output.stdout);
    let rows: Vec<&str> = stdout.lines().collect();
    assert_eq!(rows.len(), 7, "{stdout}");
    assert!(rows[3].starts_with("vidéo"), "{stdout}");
    assert!(
        rows[3].contains("h264") && rows[3].contains("1280x720"),
        "{stdout}"
    );
    assert!(rows[3].contains("25 i/s"), "{stdout}");
    assert!(
        rows[4].starts_with("audio") && rows[4].ends_with("fra"),
        "{stdout}"
    );
    assert!(
        rows[5].starts_with("audio") && rows[5].ends_with("srp"),
        "{stdout}"
    );
    assert!(
        rows[4].contains("aac") && rows[4].contains("48000 Hz"),
        "{stdout}"
    );
    assert_eq!(rows[6], "", "{stdout}");
    Ok(())
}

#[test]
fn the_six_fixtures_in_one_call_describe_five_and_report_the_corrupt_one_with_code_two()
-> TestResult {
    let Some(dir) = fixtures()? else {
        return Ok(());
    };
    let mut args = vec!["probe".to_owned(), arg(&dir.join("corrupt.mp4"))];
    args.extend(PLAYABLE.iter().map(|name| arg(&dir.join(name))));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = svarog(&args)?;
    assert_eq!(output.status.code(), Some(2));
    let stdout = text(&output.stdout);
    let described = stdout
        .lines()
        .filter(|line| line.starts_with("fichier"))
        .count();
    assert_eq!(described, PLAYABLE.len(), "{stdout}");
    assert!(!stdout.contains("corrupt.mp4"), "{stdout}");
    let errors = error_lines(&output.stderr);
    assert_eq!(errors.len(), 1, "{}", text(&output.stderr));
    assert!(errors[0].contains("corrupt.mp4"), "{}", errors[0]);
    Ok(())
}

#[test]
fn json_writes_one_parsable_line_per_playable_fixture_with_path_and_info() -> TestResult {
    let Some(dir) = fixtures()? else {
        return Ok(());
    };
    let mut args = vec!["--json".to_owned(), "probe".to_owned()];
    args.extend(PLAYABLE.iter().map(|name| arg(&dir.join(name))));
    let args: Vec<&str> = args.iter().map(String::as_str).collect();
    let output = svarog(&args)?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let lines = json_lines(&output.stdout)?;
    assert_eq!(lines.len(), PLAYABLE.len(), "{}", text(&output.stdout));
    for (line, name) in lines.iter().zip(PLAYABLE) {
        let path = line["path"].as_str().unwrap_or_default();
        assert!(path.ends_with(name), "{line}");
        let info = &line["info"];
        assert!(info["container"].is_string(), "{line}");
        let duration = info["duration"].as_str().unwrap_or_default();
        assert!(
            duration.contains('/'),
            "durée rationnelle attendue : {line}"
        );
        assert!(streams(info).next().is_some(), "{line}");
    }
    assert_eq!(lines[2]["info"]["container"], "wav");
    let languages: Vec<&serde_json::Value> = streams(&lines[4]["info"])
        .filter_map(|stream| stream.get("Audio"))
        .map(|audio| &audio["language"])
        .collect();
    assert_eq!(
        languages,
        [&serde_json::json!("fra"), &serde_json::json!("srp")]
    );
    Ok(())
}

// Les flux d'une `info` relue ; aucun si la clé manque ou n'est pas un tableau.
fn streams(info: &serde_json::Value) -> impl Iterator<Item = &serde_json::Value> {
    info["streams"].as_array().into_iter().flatten()
}

#[test]
fn a_truncated_mp4_exits_two_and_names_the_file() -> TestResult {
    if !ffprobe_installed() {
        return Ok(());
    }
    let path = temp_media("truncated.mp4");
    fs::write(&path, b"\0\0\0\x18ftypmp42")?;
    let output = svarog(&["probe", &arg(&path)])?;
    fs::remove_file(&path)?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let errors = error_lines(&output.stderr);
    assert_eq!(errors.len(), 1, "{}", text(&output.stderr));
    assert!(errors[0].contains("truncated.mp4"), "{}", errors[0]);
    Ok(())
}

#[test]
fn a_truncated_mp4_under_json_is_one_error_line_with_code_two() -> TestResult {
    if !ffprobe_installed() {
        return Ok(());
    }
    let path = temp_media("truncated-json.mp4");
    fs::write(&path, b"\0\0\0\x18ftypmp42")?;
    let output = svarog(&["--json", "probe", &arg(&path)])?;
    fs::remove_file(&path)?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let error = json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 2);
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("truncated-json.mp4"), "{message}");
    Ok(())
}

#[test]
fn a_missing_file_exits_two_and_does_not_stop_the_next_one() -> TestResult {
    let Some(dir) = fixtures()? else {
        return Ok(());
    };
    let missing = dir.join("nonexistent.mp4");
    let wav = dir.join("sine-440-10s.wav");
    let output = svarog(&["probe", &arg(&missing), &arg(&wav)])?;
    assert_eq!(output.status.code(), Some(2));
    let stdout = text(&output.stdout);
    assert!(stdout.contains("sine-440-10s.wav"), "{stdout}");
    assert!(stdout.contains("pcm_s16le"), "{stdout}");
    let errors = error_lines(&output.stderr);
    assert_eq!(errors.len(), 1, "{}", text(&output.stderr));
    assert!(errors[0].contains("nonexistent.mp4"), "{}", errors[0]);
    assert!(errors[0].contains("introuvable"), "{}", errors[0]);
    Ok(())
}

#[test]
fn without_ffmpeg_reachable_probe_exits_three_before_touching_any_file() -> TestResult {
    let empty = temp_media("empty-path");
    fs::create_dir_all(&empty)?;
    let output = process::Command::new(env!("CARGO_BIN_EXE_svarog"))
        .args(["probe", "whatever.mp4"])
        .env("PATH", &empty)
        .env_remove("SVAROG_FFMPEG_DIR")
        .env_remove("RUST_LOG")
        .env_remove("SVAROG_LOG_FORMAT")
        .output()?;
    fs::remove_dir_all(&empty)?;
    assert_eq!(output.status.code(), Some(3), "{}", text(&output.stderr));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("introuvables"), "{stderr}");
    assert!(!stderr.contains("whatever.mp4"), "{stderr}");
    Ok(())
}

#[test]
fn probe_without_a_file_is_a_usage_error() -> TestResult {
    let output = svarog(&["probe"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    assert!(
        text(&output.stderr).contains("FICHIER"),
        "{}",
        text(&output.stderr)
    );
    Ok(())
}
