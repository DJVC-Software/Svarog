//! Les deux critères de SV-079 qui demandent un rendu réel de
//! `fixtures::multitrack()` en 1080p : la progression reçue au moins cinq
//! fois, et une annulation à 30 % qui ne laisse rien sur le disque.
//!
//! Ce qui donne à la fixture des médias et une police du poste est dans
//! `common/multitrack.rs`, qui dit pourquoi.
//!
//! Le budget de docs/INGENIERIE.md § 4.2 — « rendu 1080p H.264, CPU
//! 8 cœurs, ≥ 1× temps réel » — est mesuré et écrit sur stderr, non
//! asserté : il vaut pour huit cœurs, et ni un runner partagé ni un poste
//! de développement n'en disent rien. Le tenir en continu est l'affaire
//! du jalon M9 (SV-179).
//!
//! Le ffmpeg est celui que `media` trouve et vérifie
//! ([`FfmpegBinaries::discover`]) ; sans ffmpeg utilisable sur ce poste,
//! ou sans police connue, le test le dit sur stderr et rend `Ok(())`,
//! comme `tests/compile.rs`.

// Ce que le poste apporte — polices, ffmpeg — et la mesure du budget de
// rendu se disent au lecteur du journal de test ; le test n'installe
// aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, Prober, ProxyPolicy, Stream};
use svarog_render::{Error, FfmpegRenderer, Launch, RenderJob, RenderResult, Renderer};
use svarog_timeline::Timecode;
use tokio::runtime::Runtime;

mod common;

use common::{Recorder, multitrack};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le lancement de `job` observé par `sink`, qui arme aussi son
/// annulation.
///
/// L'appelant nomme son rendu depuis SV-080, et un test n'en lance qu'un.
fn launch(job: RenderJob, sink: &Arc<Recorder>) -> Result<Launch, Box<dyn StdError>> {
    Ok(Launch {
        id: common::render_id(1)?,
        job,
        sink: Arc::clone(sink) as _,
        cancel: Arc::new(sink.stop()),
    })
}

/// Lance `launch` et rend son issue.
fn render(
    runtime: &Runtime,
    binaries: &FfmpegBinaries,
    launch: Launch,
) -> Result<RenderResult, Error> {
    let renderer = runtime.block_on(FfmpegRenderer::new(
        binaries.clone(),
        runtime.handle().clone(),
        ProxyPolicy::default().max_height,
    ));
    // L'attente bloque le fil du test, hors de l'exécuteur, comme le port
    // le demande.
    renderer.start(launch)?.wait()
}

/// Ce que la sonde doit dire du rendu : la durée à une trame près, et
/// l'image de la timeline.
fn check(binaries: &FfmpegBinaries, output: &Path, expected: Timecode) -> TestResult {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let info = prober.probe(output)?;
    let frame = Timecode::new(1, 25)?;
    let delta = info.duration.checked_sub(expected)?;
    assert!(
        Timecode::new(-1, 25)? <= delta && delta <= frame,
        "durée {:?} s, attendu {expected:?} s à une trame près",
        info.duration
    );
    let picture = info
        .streams
        .iter()
        .find_map(|stream| match stream {
            Stream::Video { width, height, .. } => Some((*width, *height)),
            _ => None,
        })
        .ok_or("aucun flux vidéo dans le rendu")?;
    assert_eq!(picture, (1_920, 1_080));
    Ok(())
}

/// Le rapport du temps rendu au temps mis, en centièmes : le budget de
/// docs/INGENIERIE.md § 4.2 vaut 100.
fn times_real_time(duration: Timecode, elapsed: Duration) -> i128 {
    let rendered = i128::from(duration.num()) * 1_000_000 / i128::from(duration.den().get());
    let spent = i128::try_from(elapsed.as_micros())
        .unwrap_or(i128::MAX)
        .max(1);
    rendered * 100 / spent
}

/// Les dossiers provisoires que ce processus a laissés derrière lui.
fn leftovers() -> Result<Vec<PathBuf>, Box<dyn StdError>> {
    let prefix = format!("svarog-render-{}-", std::process::id());
    let mut found = Vec::new();
    for entry in fs::read_dir(std::env::temp_dir())?.flatten() {
        let path = entry.path();
        let ours = path
            .file_name()
            .and_then(|name| name.to_str())
            .is_some_and(|name| name.starts_with(&prefix));
        if ours {
            found.push(path);
        }
    }
    Ok(found)
}

/// Le ffmpeg et la police du poste, ou la raison de ne pas jouer.
fn machine(test: &str) -> Result<Option<(FfmpegBinaries, String)>, Box<dyn StdError>> {
    let Some(binaries) = common::ffmpeg(test)? else {
        return Ok(None);
    };
    let Some(family) = multitrack::installed_family()? else {
        eprintln!("{test} : aucune police connue sur ce poste, non joué");
        return Ok(None);
    };
    eprintln!("{test} : les calques texte sont rendus en « {family} »");
    Ok(Some((binaries, family)))
}

#[test]
fn a_1080p_multitrack_render_writes_the_output_and_reports_its_progress() -> TestResult {
    let Some((binaries, family)) = machine("rendu 1080p")? else {
        return Ok(());
    };
    let dir = common::temp_dir("rendu-1080p")?;
    let output = dir.join("final.mp4");
    let job = multitrack::job(&binaries, &output, &family)?;
    let sink = Arc::new(Recorder::watching());

    let runtime = common::runtime()?;
    let result = render(&runtime, &binaries, launch(job, &sink)?)?;

    assert_eq!(result.path, output);
    assert_eq!(result.duration, Timecode::new(5, 1)?);
    let blocks = sink.blocks();
    assert!(
        blocks.len() >= 5,
        "{} bloc(s) de progression, cinq attendus au moins",
        blocks.len()
    );
    let reached = blocks.iter().filter_map(|block| block.percent).max();
    assert!(
        reached.is_some_and(|percent| percent.value() > 0),
        "aucun bloc n'a dit où en était le rendu : {blocks:?}"
    );
    check(&binaries, &output, result.duration)?;

    let ratio = times_real_time(result.duration, result.elapsed);
    eprintln!(
        "rendu 1080p : 5 s rendues en {:?}, soit {}.{:02}× le temps réel (budget § 4.2 : ≥ 1×)",
        result.elapsed,
        ratio / 100,
        ratio % 100
    );
    // Le dossier ne s'efface qu'après un rendu vérifié : un échec le
    // laisse à inspecter.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn a_render_that_ffmpeg_refuses_names_its_exit_and_leaves_nothing_behind() -> TestResult {
    let Some((binaries, family)) = machine("échec")? else {
        return Ok(());
    };
    let dir = common::temp_dir("echec")?;
    // Un dossier de sortie qui n'existe pas : ffmpeg accepte le graphe,
    // puis s'arrête en ouvrant le fichier. Les cinquante dernières lignes
    // de son stderr partent au journal, en `warn`.
    let output = dir.join("absent").join("final.mp4");
    let job = multitrack::job(&binaries, &output, &family)?;
    let sink = Arc::new(Recorder::watching());

    let runtime = common::runtime()?;
    let outcome = render(&runtime, &binaries, launch(job, &sink)?);

    assert!(
        matches!(&outcome, Err(Error::Ffmpeg { status }) if !status.success()),
        "attendu l'échec de ffmpeg, obtenu {outcome:?}"
    );
    assert!(!output.exists(), "{} est resté", output.display());
    assert_eq!(
        leftovers()?,
        Vec::<PathBuf>::new(),
        "des dossiers provisoires sont restés"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

#[test]
fn a_cancellation_at_thirty_percent_leaves_neither_output_nor_leftovers() -> TestResult {
    let Some((binaries, family)) = machine("annulation")? else {
        return Ok(());
    };
    let dir = common::temp_dir("annulation")?;
    let output = dir.join("final.mp4");
    let job = multitrack::job(&binaries, &output, &family)?;
    let sink = Arc::new(Recorder::cancelling_at(30));

    let runtime = common::runtime()?;
    let outcome = render(&runtime, &binaries, launch(job, &sink)?);

    assert!(
        matches!(outcome, Err(Error::Cancelled)),
        "attendu l'annulation, obtenu {outcome:?}"
    );
    let blocks = sink.blocks();
    let reached = blocks.iter().filter_map(|block| block.percent).max();
    assert!(
        reached.is_some_and(|percent| percent.value() >= 30),
        "l'arrêt n'a pas été demandé à 30 % : {blocks:?}"
    );
    assert!(
        !output.exists(),
        "{} est resté : le rendu partiel n'a pas été effacé",
        output.display()
    );
    assert_eq!(
        leftovers()?,
        Vec::<PathBuf>::new(),
        "des dossiers provisoires sont restés"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
