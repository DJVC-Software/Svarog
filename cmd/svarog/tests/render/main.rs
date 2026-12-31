//! `svarog render` sur un projet de fixture, par le binaire réel
//! (SV-172) : ce qu'il écrit, où, et avec quel code.
//!
//! Le projet vient du banc (`render/bench.rs`), qui le compose et l'écrit
//! dans un répertoire temporaire.
//!
//! **Le harnais n'a pas de terminal.** `Command::output` donne des tubes à
//! stdout et à stderr : ce qui est éprouvé ici est la forme hors terminal,
//! une ligne JSON par bloc de progression. La barre, elle, n'est jugée que
//! par le test de sa mise en forme (`cli/src/render/progress.rs`) —
//! fabriquer un pseudo-terminal sous Windows demanderait du `unsafe`, que
//! ce dépôt interdit.
//!
//! Sans ffmpeg sur le `PATH`, chaque test le dit sur stderr et rend
//! `Ok(())` : **sur un poste nu il ne prouve rien**. Avec ffmpeg, tout le
//! reste — médias de `just fixtures` absents, projet qui ne se sérialise
//! plus, import inattendu — **fait tomber le banc** au lieu de le faire
//! passer en silence ; c'est la coupure de `probe.rs`.

// Ce que le poste n'apporte pas se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;

use self::bench::{ffmpeg_installed, prepared, refused};
use self::common::{svarog, text};

mod bench;
// Ce banc-ci est un répertoire : sans ce chemin, `common` se chercherait à
// côté de `main.rs` au lieu des modules que les trois bancs du binaire
// partagent.
#[path = "../common/mod.rs"]
mod common;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les objets JSON de stderr qui portent la clé `progress`.
fn progress_blocks(stderr: &[u8]) -> Result<Vec<serde_json::Value>, Box<dyn StdError>> {
    let mut blocks = Vec::new();
    for line in text(stderr).lines().filter(|line| !line.trim().is_empty()) {
        let value: serde_json::Value = serde_json::from_str(line)?;
        if let Some(block) = value.get("progress") {
            blocks.push(block.clone());
        }
    }
    Ok(blocks)
}

#[test]
fn a_fixture_project_is_rendered_to_the_file_it_names() -> TestResult {
    let Some(bench) = prepared("rendered")? else {
        return Ok(());
    };
    let output = svarog(&[
        "render",
        &bench.project.to_string_lossy(),
        "--out",
        &bench.out.to_string_lossy(),
        "--preset",
        "youtube-1080p",
    ])?;
    let stdout = text(&output.stdout);
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let written = fs::metadata(&bench.out)?;
    assert!(written.len() > 0, "le rendu a écrit un fichier vide");
    assert!(stdout.contains("fichier"), "{stdout}");
    assert!(
        stdout.contains(&bench.out.display().to_string()),
        "{stdout}"
    );
    assert!(stdout.contains("00:00:05.000"), "{stdout}");
    Ok(())
}

#[test]
fn under_json_the_result_is_one_line_naming_the_file_and_its_times() -> TestResult {
    let Some(bench) = prepared("json")? else {
        return Ok(());
    };
    let output = svarog(&[
        "--json",
        "render",
        &bench.project.to_string_lossy(),
        "--out",
        &bench.out.to_string_lossy(),
        "--preset",
        "youtube-1080p",
    ])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let stdout = text(&output.stdout);
    assert_eq!(stdout.lines().count(), 1, "{stdout}");
    let parsed: serde_json::Value = serde_json::from_str(stdout.trim())?;
    assert_eq!(parsed["path"], bench.out.to_string_lossy().as_ref());
    assert_eq!(parsed["duration"], "5/1");
    assert!(
        parsed["elapsed_ms"].as_u64().is_some_and(|ms| ms > 0),
        "{parsed}"
    );
    Ok(())
}

/// Hors terminal, la progression se relit : un objet par bloc, celui que
/// le domaine sérialise, et l'avancement y croît jusqu'à la fin.
#[test]
fn out_of_a_terminal_each_block_of_progress_is_one_json_object_on_stderr() -> TestResult {
    let Some(bench) = prepared("progress")? else {
        return Ok(());
    };
    let output = svarog(&[
        "render",
        &bench.project.to_string_lossy(),
        "--out",
        &bench.out.to_string_lossy(),
        "--preset",
        "youtube-1080p",
    ])?;
    assert_eq!(output.status.code(), Some(0), "{}", text(&output.stderr));
    let blocks = progress_blocks(&output.stderr)?;
    let [first, .., last] = blocks.as_slice() else {
        return Err(format!("moins de deux blocs de progression : {blocks:?}").into());
    };
    assert!(first["out_time"].is_string(), "{first}");
    assert!(first["frame"].is_number(), "{first}");
    let percent = |block: &serde_json::Value| block["percent"].as_u64();
    assert!(percent(last) >= percent(first), "{first} puis {last}");
    // Rien n'affirme ici que le dernier bloc atteigne 100 % : il n'est
    // visible que de son écriture par ffmpeg jusqu'à ce que la file
    // consigne `Done`, et une interrogation toutes les cent millisecondes
    // peut manquer cette fenêtre entière (`cli/src/render.rs`, `POLL`).
    // L'exiger ferait un test qui tombe sans qu'aucun code n'ait changé.
    //
    // ffmpeg écrit un bloc sans mesure entre les deux clips, que le
    // domaine rend à zéro : mesuré sur `simple_cut`, il arrive après 72 %.
    // S'il était montré, la progression reculerait sous les yeux de qui
    // la relit.
    for pair in blocks.windows(2) {
        let [before, after] = pair else {
            return Err("fenêtre de deux blocs attendue".into());
        };
        assert!(
            percent(after) >= percent(before),
            "la progression a reculé : {before} puis {after}"
        );
    }
    Ok(())
}

/// Un rendu que le compilateur refuse : le refus du domaine sort en code
/// 2, et stdout reste vide — une ligne de résultat pour un fichier qui
/// n'a pas été écrit tromperait le script qui la relit.
#[test]
fn a_refused_render_exits_two_and_writes_no_result() -> TestResult {
    if !ffmpeg_installed() {
        eprintln!("rendu non éprouvé : ffmpeg ou ffprobe absent du PATH");
        return Ok(());
    }
    let bench = refused()?;
    let output = svarog(&[
        "--json",
        "render",
        &bench.project.to_string_lossy(),
        "--out",
        &bench.out.to_string_lossy(),
        "--preset",
        "youtube-1080p",
    ])?;
    assert_eq!(output.status.code(), Some(2), "{}", text(&output.stderr));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let error = common::json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 2);
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("timeline vide"), "{message}");
    Ok(())
}

#[test]
fn a_project_that_is_not_there_exits_two_and_names_it() -> TestResult {
    let output = svarog(&[
        "render",
        "inexistant.svarog",
        "--out",
        "final.mp4",
        "--preset",
        "youtube-1080p",
    ])?;
    assert_eq!(output.status.code(), Some(2));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let stderr = text(&output.stderr);
    assert!(stderr.contains("inexistant.svarog"), "{stderr}");
    Ok(())
}

#[test]
fn an_unknown_preset_is_refused_before_anything_is_opened() -> TestResult {
    let output = svarog(&[
        "--json",
        "render",
        "inexistant.svarog",
        "--out",
        "final.mp4",
        "--preset",
        "youtube-720p",
    ])?;
    assert_eq!(output.status.code(), Some(1));
    assert!(output.stdout.is_empty(), "{}", text(&output.stdout));
    let error = common::json_error(&output.stderr)?;
    assert_eq!(error["error"]["code"], 1);
    let message = error["error"]["message"].as_str().unwrap_or_default();
    assert!(message.contains("youtube-720p"), "{message}");
    assert!(
        message.contains("youtube-1080p, youtube-2160p, prores-proxy"),
        "{message}"
    );
    Ok(())
}
