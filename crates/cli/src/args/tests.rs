//! Ce que la ligne de commande accepte, refuse et décide, éprouvé sur
//! `Cli` lui-même : les arguments d'une sous-commande, les options
//! globales posées après elle, et le journal qu'elles déplacent.

use std::error::Error as StdError;

use clap::CommandFactory;
use svarog_platform::log::LogFormat;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

#[test]
fn the_declared_command_line_is_consistent() {
    Cli::command().debug_assert();
}

#[test]
fn global_flags_are_accepted_after_the_subcommand() -> TestResult {
    let cli = Cli::try_parse_from(["svarog", "transcribe", "--json", "--log-level", "debug"])?;
    assert!(cli.json);
    assert_eq!(cli.log_level, Some(LogLevel::Debug));
    assert_eq!(cli.format(), Format::Json);
    assert!(matches!(cli.command, Command::Transcribe));
    Ok(())
}

#[test]
fn probe_collects_its_files_in_order_and_global_flags_after_them() -> TestResult {
    let cli = Cli::try_parse_from(["svarog", "probe", "a.mp4", "b.wav", "--json"])?;
    assert!(cli.json);
    let Command::Probe { files } = cli.command else {
        return Err(format!("attendu probe, obtenu {:?}", cli.command).into());
    };
    assert_eq!(files, [PathBuf::from("a.mp4"), PathBuf::from("b.wav")]);
    Ok(())
}

#[test]
fn probe_without_a_file_is_refused() {
    let refused = Cli::try_parse_from(["svarog", "probe"]);
    assert!(
        refused.as_ref().is_err_and(clap::Error::use_stderr),
        "{refused:?}"
    );
}

#[test]
fn render_takes_the_project_then_its_output_and_its_preset() -> TestResult {
    let cli = Cli::try_parse_from([
        "svarog",
        "render",
        "montage.svarog",
        "--out",
        "final.mp4",
        "--preset",
        "youtube-2160p",
    ])?;
    let Command::Render(args) = cli.command else {
        return Err(format!("attendu render, obtenu {:?}", cli.command).into());
    };
    assert_eq!(args.project, PathBuf::from("montage.svarog"));
    assert_eq!(args.out, PathBuf::from("final.mp4"));
    assert_eq!(args.preset, Preset::YouTube2160p);
    Ok(())
}

/// Les trois noms sont un contrat : un script les écrit tels quels.
#[test]
fn each_preset_is_named_in_kebab_case() -> TestResult {
    let named = [
        ("youtube-1080p", Preset::YouTube1080p),
        ("youtube-2160p", Preset::YouTube2160p),
        ("prores-proxy", Preset::ProResProxy),
    ];
    for (name, preset) in named {
        let cli = Cli::try_parse_from([
            "svarog", "render", "p.svarog", "--out", "f", "--preset", name,
        ])?;
        let Command::Render(args) = cli.command else {
            return Err(format!("attendu render pour {name}").into());
        };
        assert_eq!(args.preset, preset, "{name}");
    }
    Ok(())
}

/// `--out` et `--preset` sont l'un et l'autre dans le contrat — le jalon
/// les écrit sans crochets, là où `[--range]` en porte. Sans ce second
/// cas, poser un défaut sur `preset` ne ferait tomber aucun test : les
/// autres invocations le passent toutes explicitement.
#[test]
fn render_without_an_output_or_without_a_preset_is_refused() {
    let incomplete = [
        ["svarog", "render", "p.svarog", "--preset", "youtube-1080p"],
        ["svarog", "render", "p.svarog", "--out", "f.mp4"],
    ];
    for args in incomplete {
        let refused = Cli::try_parse_from(args);
        assert!(
            refused.as_ref().is_err_and(clap::Error::use_stderr),
            "{args:?} : {refused:?}"
        );
    }
}

/// Ce que SV-152 a tranché vaut ici : le domaine n'a aucun champ de
/// normalisation, et l'intervalle que le moteur sait rendre depuis
/// SV-081 n'est publié par aucune interface tant que le ticket qui porte
/// l'option ne lui a pas donné sa grammaire et ses refus.
#[test]
fn neither_range_nor_loudness_is_offered() {
    for option in ["--range", "--loudness"] {
        let refused = Cli::try_parse_from([
            "svarog",
            "render",
            "p.svarog",
            "--out",
            "f.mp4",
            "--preset",
            "youtube-1080p",
            option,
            "0..2",
        ]);
        assert!(
            refused.as_ref().is_err_and(clap::Error::use_stderr),
            "{option} : {refused:?}"
        );
    }
}

#[test]
fn log_level_replaces_the_filter_and_log_file_the_target() -> TestResult {
    let cli = Cli::try_parse_from([
        "svarog",
        "--log-level",
        "warn",
        "--log-file",
        "svarog.log",
        "transcribe",
    ])?;
    let configured = LogConfig {
        filter: "info,svarog_media=debug".to_owned(),
        format: LogFormat::Json,
        file: None,
    };
    let log = cli.logging(configured);
    assert_eq!(log.filter, "warn");
    assert_eq!(log.file, Some(PathBuf::from("svarog.log")));
    assert_eq!(log.format, LogFormat::Json);
    Ok(())
}

#[test]
fn without_journal_flags_the_configuration_is_kept() -> TestResult {
    let cli = Cli::try_parse_from(["svarog", "transcribe"])?;
    let configured = LogConfig {
        filter: "svarog_render=trace".to_owned(),
        format: LogFormat::Text,
        file: Some(PathBuf::from("configured.log")),
    };
    assert_eq!(cli.logging(configured.clone()), configured);
    Ok(())
}

#[test]
fn the_json_flag_is_read_from_raw_arguments_up_to_the_double_dash() {
    let args = |list: &[&str]| -> Vec<OsString> { list.iter().map(OsString::from).collect() };
    assert!(wants_json(&args(&["svarog", "--json", "inexistant"])));
    assert!(wants_json(&args(&["svarog", "inexistant", "--json"])));
    assert!(!wants_json(&args(&["svarog", "inexistant"])));
    assert!(!wants_json(&args(&[
        "svarog",
        "inexistant",
        "--",
        "--json"
    ])));
    assert!(
        !wants_json(&args(&["--json"])),
        "argv[0] n'est pas une option"
    );
}
