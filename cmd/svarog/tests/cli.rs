//! Le binaire réel, tel qu'un script l'appelle : codes de sortie, stdout,
//! stderr (SV-169). `transcribe` tient le rôle de la sous-commande déclarée
//! mais pas encore livrée ; `probe` a son banc dans `probe.rs`.

use std::error::Error as StdError;
use std::fs;
use std::path::PathBuf;
use std::process::Command;

use common::{json_error, svarog, text};

mod common;

type TestResult = Result<(), Box<dyn StdError>>;

const SUBCOMMANDS: [&str; 8] = [
    "probe",
    "transcribe",
    "render",
    "project",
    "schema",
    "localize",
    "batch",
    "completions",
];

// Lignes du journal — JSON hors terminal — au niveau demandé.
fn journal_events(journal: &str, level: &str) -> Result<Vec<serde_json::Value>, Box<dyn StdError>> {
    let events = journal
        .lines()
        .map(serde_json::from_str::<serde_json::Value>)
        .collect::<Result<Vec<_>, _>>()?;
    Ok(events
        .into_iter()
        .filter(|event| event["level"] == level)
        .collect())
}

// Un fichier par test, dans le dossier temporaire du système.
fn temp_log(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("svarog-cli-{}-{name}.log", std::process::id()))
}

#[test]
fn help_exits_zero_and_lists_the_subcommands() -> TestResult {
    let output = svarog(&["--help"])?;
    assert_eq!(output.status.code(), Some(0));
    let help = text(&output.stdout);
    for name in SUBCOMMANDS {
        assert!(help.contains(name), "{name} manque dans :\n{help}");
    }
    assert!(help.contains("Usage: svarog "), "{help}");
    assert!(output.stderr.is_empty(), "{}", text(&output.stderr));
    Ok(())
}

#[test]
fn version_prints_the_name_and_a_version_on_stdout() -> TestResult {
    let output = svarog(&["--version"])?;
    assert_eq!(output.status.code(), Some(0));
    let line = text(&output.stdout);
    let version = line.strip_prefix("svarog ").unwrap_or_default().trim_end();
    let numbers = version
        .split('.')
        .filter(|part| part.parse::<u32>().is_ok());
    assert_eq!(numbers.count(), 3, "{line}");
    Ok(())
}

#[test]
fn an_unknown_subcommand_exits_one_with_a_message_on_stderr_and_nothing_on_stdout() -> TestResult {
    let output = svarog(&["inexistant"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("inexistant"), "{stderr}");
    Ok(())
}

#[test]
fn an_unknown_subcommand_under_json_writes_one_json_error_on_stderr() -> TestResult {
    let output = svarog(&["--json", "inexistant"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let error = json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 1);
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("inexistant"), "{message}");
    Ok(())
}

#[test]
fn a_refused_value_under_json_keeps_the_possible_values_in_the_message() -> TestResult {
    let output = svarog(&["--json", "--log-level", "loud", "transcribe"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let error = json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 1);
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("'loud'"), "{message}");
    assert!(
        message.contains("[possible values: trace, debug, info, warn, error]"),
        "{message}"
    );
    Ok(())
}

#[test]
fn no_subcommand_is_a_usage_error() -> TestResult {
    let output = svarog(&[])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    assert!(!output.stderr.is_empty());
    Ok(())
}

#[test]
fn a_declared_subcommand_not_yet_delivered_exits_one_and_names_itself() -> TestResult {
    let output = svarog(&["transcribe"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("transcribe"), "{stderr}");
    Ok(())
}

#[test]
fn the_json_flag_is_global_and_shapes_the_not_yet_delivered_error() -> TestResult {
    let output = svarog(&["transcribe", "--json"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let error = json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 1);
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("transcribe"), "{message}");
    Ok(())
}

#[test]
fn the_journal_goes_to_the_log_file_and_not_to_stderr() -> TestResult {
    let path = temp_log("journal");
    let arg = path.to_string_lossy().into_owned();
    let output = svarog(&["--log-level", "debug", "--log-file", &arg, "transcribe"])?;
    let journal = fs::read_to_string(&path)?;
    fs::remove_file(&path)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(journal.contains("commande reçue"), "{journal}");
    assert!(journal.contains("Transcribe"), "{journal}");
    assert!(
        !text(&output.stderr).contains("commande reçue"),
        "{}",
        text(&output.stderr)
    );
    Ok(())
}

#[test]
fn log_level_gates_what_the_journal_receives() -> TestResult {
    let path = temp_log("gated");
    let arg = path.to_string_lossy().into_owned();
    let output = svarog(&["--log-level", "info", "--log-file", &arg, "transcribe"])?;
    let journal = fs::read_to_string(&path)?;
    fs::remove_file(&path)?;
    assert_eq!(output.status.code(), Some(1));
    assert!(journal_events(&journal, "DEBUG")?.is_empty(), "{journal}");
    assert!(!journal.contains("commande reçue"), "{journal}");
    Ok(())
}

#[test]
fn a_failure_is_journaled_once_in_the_log_file_with_its_code() -> TestResult {
    let path = temp_log("failure");
    let arg = path.to_string_lossy().into_owned();
    let output = svarog(&["--log-file", &arg, "transcribe"])?;
    let journal = fs::read_to_string(&path)?;
    fs::remove_file(&path)?;
    assert_eq!(output.status.code(), Some(1));
    let errors = journal_events(&journal, "ERROR")?;
    let [event] = errors.as_slice() else {
        return Err(format!("l'échec n'est pas journalisé une seule fois :\n{journal}").into());
    };
    assert_eq!(event["fields"]["code"], 1, "{journal}");
    let message = event["fields"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("transcribe"), "{journal}");
    assert!(message.contains("SV-171"), "{journal}");
    Ok(())
}

#[test]
fn by_default_the_journal_goes_to_stderr() -> TestResult {
    let output = svarog(&["--log-level", "debug", "transcribe"])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    assert!(
        text(&output.stderr).contains("commande reçue"),
        "{}",
        text(&output.stderr)
    );
    Ok(())
}

#[test]
fn an_unopenable_log_file_exits_two_and_names_the_path() -> TestResult {
    let output = svarog(&[
        "--log-file",
        "/nonexistent/svarog-cli/journal.log",
        "transcribe",
    ])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("journal.log"), "{stderr}");
    Ok(())
}

#[test]
fn an_unopenable_log_file_under_json_carries_code_two() -> TestResult {
    let output = svarog(&[
        "--json",
        "--log-file",
        "/nonexistent/svarog-cli/journal.log",
        "transcribe",
    ])?;
    assert_eq!(output.status.code(), Some(2));
    let error = json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 2);
    Ok(())
}

#[test]
fn an_invalid_rust_log_from_the_environment_exits_one() -> TestResult {
    let output = Command::new(env!("CARGO_BIN_EXE_svarog"))
        .args(["transcribe"])
        .env("RUST_LOG", "svarog=loud")
        .output()?;
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("svarog=loud"), "{stderr}");
    Ok(())
}

#[test]
fn without_a_log_file_the_failure_is_said_once_on_stderr() -> TestResult {
    let output = svarog(&["transcribe"])?;
    assert_eq!(output.status.code(), Some(1));
    let stderr = text(&output.stderr);
    let lines: Vec<&str> = stderr
        .lines()
        .filter(|line| !line.trim().is_empty())
        .collect();
    assert_eq!(lines.len(), 1, "{stderr}");
    assert!(lines[0].starts_with("error: "), "{stderr}");
    Ok(())
}
