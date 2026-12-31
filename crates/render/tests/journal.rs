//! L'étape « journal » de SV-079 : d'un rendu qui échoue, le journal
//! garde la ligne de commande complète, le script de filtres, le code de
//! sortie, et les cinquante dernières lignes de stderr.
//!
//! C'est ce qui rend un rendu inspectable (docs/INGENIERIE.md § 2.5) et
//! ce dont vit la correction d'un échec (§ 5.3) : sans la ligne de commande on
//! ne rejoue rien, sans le script de filtres on ne sait pas ce qui a été
//! demandé, sans les dernières lignes de ffmpeg on ne sait pas pourquoi.
//!
//! L'abonné est celui de tout le processus, non celui du fil du test :
//! la tâche de suivi journalise depuis un fil de l'exécuteur
//! (`common/journal.rs` dit pourquoi). Il est posé sous
//! `svarog_render=debug`, le seul niveau où le contenu du graphe se lit ;
//! ce que le ticket nomme par ailleurs est en `info` et en `warn`.
//!
//! Le rendu qui échoue est celui de `tests/renderer.rs` : un dossier de
//! sortie qui n'existe pas. ffmpeg accepte le graphe — donc la ligne de
//! commande et le script sont bons — puis s'arrête en ouvrant le
//! fichier, ce qui est exactement l'échec qu'un journal doit expliquer.
//!
//! Sans ffmpeg utilisable sur ce poste, ou sans police connue, le test le
//! dit sur stderr et rend `Ok(())`, comme `tests/renderer.rs`.

// Ce que le poste apporte se dit au lecteur du journal de test ; l'abonné
// posé ici ne capture que le crate, stderr est ce qu'il reste.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::sync::Arc;

use svarog_media::ProxyPolicy;
use svarog_render::{Error, FfmpegRenderer, Launch, Renderer};

mod common;

use common::journal::Journal;
use common::{Recorder, multitrack};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le nom que l'appelant donne à son rendu.
///
/// Sept, et non un : l'adaptateur a perdu son compteur avec SV-080, et
/// ce compteur partait de un. Nommer le rendu `1` laisserait l'assertion
/// d'en bas passer tout autant s'il revenait.
const NAMED: u64 = 7;

/// La ligne de commande, entière et rejouable telle quelle : le binaire,
/// les options de suivi, le script de filtres, les `-map`, l'encodage et
/// le fichier à écrire.
fn assert_the_command_can_be_replayed(lines: &[String], output: &Path) -> TestResult {
    let started = Journal::line_with(lines, "INFO", "rendu lancé")?;
    for part in [
        "ffmpeg",
        "-progress pipe:2",
        "-/filter_complex",
        "filters.txt",
        "-map",
        "-c:v",
    ] {
        assert!(started.contains(part), "« {part} » absent de : {started}");
    }
    assert!(
        started.contains(&output.display().to_string()),
        "la sortie n'est pas sur la ligne de commande : {started}"
    );
    Ok(())
}

/// Le script de filtres : où il est, et ce qui y a été écrit — sans quoi
/// on ne saurait pas ce qui a été demandé à ffmpeg.
fn assert_the_filter_script_is_named_and_written(lines: &[String]) -> TestResult {
    let compiled = Journal::line_with(lines, "DEBUG", "graphe compilé")?;
    assert!(
        compiled.contains("filters.txt"),
        "le script n'est pas nommé : {compiled}"
    );
    assert!(
        compiled.contains("concat=") && compiled.contains("drawtext="),
        "le graphe n'est pas au journal : {compiled}"
    );
    Ok(())
}

/// Le nom du rendu, celui que l'appelant a donné et que l'adaptateur ne
/// forge pas : un seul espace d'identifiants, donc une ligne de journal
/// que l'agent MCP saura rattacher à ce qu'il a soumis (SV-152).
fn assert_the_render_carries_the_caller_s_name(lines: &[String]) -> TestResult {
    let started = Journal::line_with(lines, "INFO", "rendu lancé")?;
    assert!(
        started.contains(&format!("render={NAMED}")),
        "le journal ne nomme pas le rendu {NAMED} : {started}"
    );
    Ok(())
}

/// Le code de sortie du processus, et le temps qu'il a pris.
fn assert_the_exit_is_named(lines: &[String]) -> TestResult {
    let finished = Journal::line_with(lines, "INFO", "ffmpeg terminé")?;
    assert!(
        finished.contains("status=") && finished.contains("elapsed="),
        "le code de sortie n'est pas au journal : {finished}"
    );
    Ok(())
}

/// Les dernières lignes de stderr : la prose de ffmpeg, celle qui dit la
/// cause, et elle seule — la progression arrive sur le même flux et
/// l'aurait chassée de la fenêtre.
fn assert_ffmpeg_s_last_lines_are_kept(lines: &[String]) -> TestResult {
    let failed = Journal::line_with(lines, "WARN", "rendu en échec")?;
    let tail = failed
        .split_once("stderr=")
        .map(|(_, tail)| tail)
        .ok_or("aucun stderr au journal de l'échec")?;
    assert!(
        tail.contains("final.mp4"),
        "ffmpeg n'a pas dit quel fichier : {tail}"
    );
    assert!(
        !tail.contains("out_time_us=") && !tail.contains("progress="),
        "la progression a chassé la cause de l'échec : {tail}"
    );
    Ok(())
}

#[test]
fn a_failed_render_journals_the_command_the_script_the_exit_and_ffmpeg_s_last_lines() -> TestResult
{
    let Some(binaries) = common::ffmpeg("journal")? else {
        return Ok(());
    };
    let Some(family) = multitrack::installed_family()? else {
        eprintln!("journal : aucune police connue sur ce poste, non joué");
        return Ok(());
    };
    let journal = Journal::global("svarog_render=debug")?;
    let dir = common::temp_dir("journal")?;
    // Le dossier de sortie n'existe pas : ffmpeg prend le graphe, puis
    // échoue en ouvrant le fichier.
    let output = dir.join("absent").join("final.mp4");
    let job = multitrack::job(&binaries, &output, &family)?;

    let runtime = common::runtime()?;
    let renderer = runtime.block_on(FfmpegRenderer::new(
        binaries.clone(),
        runtime.handle().clone(),
        ProxyPolicy::default().max_height,
    ));
    let sink = Arc::new(Recorder::watching());
    // L'appelant nomme son rendu depuis SV-080 ; c'est ce nom que le
    // champ `render=` du journal porte, et que le test vérifie plus bas.
    let launch = Launch {
        id: common::render_id(NAMED)?,
        job,
        sink: Arc::clone(&sink) as _,
        cancel: Arc::new(sink.stop()),
    };
    let outcome = renderer.start(launch)?.wait();
    assert!(
        matches!(&outcome, Err(Error::Ffmpeg { status }) if !status.success()),
        "attendu l'échec de ffmpeg, obtenu {outcome:?}"
    );

    let lines = journal.lines();
    assert_the_command_can_be_replayed(&lines, &output)?;
    assert_the_render_carries_the_caller_s_name(&lines)?;
    assert_the_filter_script_is_named_and_written(&lines)?;
    assert_the_exit_is_named(&lines)?;
    assert_ffmpeg_s_last_lines_are_kept(&lines)?;

    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
