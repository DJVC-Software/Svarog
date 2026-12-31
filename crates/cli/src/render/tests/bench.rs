//! Ce qu'un poste équipé prouve, et lui seul : un vrai ffmpeg arrêté en
//! route n'a rien laissé sur le disque.
//!
//! **La coupure est l'absence de ffmpeg, et rien d'autre.** Sans lui, le
//! banc le dit sur stderr et rend `Ok(())` ; avec lui mais sans les médias
//! de `just fixtures`, il échoue en disant quoi lancer, et toute autre
//! erreur — un projet qui ne se compose plus, un import qui ne rend plus
//! l'identifiant attendu — remonte telle quelle. Un garde-fou qui avale
//! tout ferait passer une régression pour un poste nu.

// Ce que le poste n'apporte pas se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, Instant};

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{OutputPreset, RenderJob, RenderOutput};
use svarog_timeline::{IdGen, MediaId, Timeline, fixtures};

use crate::render::progress::Reporter;
use crate::render::{Outcome, POLL, engine, follow};

use super::TestResult;

/// Les deux médias des deux clips de `fixtures::simple_cut` : deux
/// contenus distincts, parce que l'index identifie par empreinte et que
/// deux fichiers identiques ne feraient qu'un média.
const PICTURES: [&str; 2] = ["testsrc-1080p-10s.mp4", "testsrc-2audio-5s.mp4"];

/// Au-delà, ffmpeg n'a rien écrit : c'est le test qui abandonne.
const DEADLINE: Duration = Duration::from_secs(60);

/// Délai de la sonde des médias de fixture.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Oracle indépendant de `media` : le système résout `ffmpeg` et
/// `ffprobe` sur le `PATH`, ou ne les trouve pas.
///
/// Sonder le poste avec `FfmpegBinaries::discover` — ce que `engine::start`
/// appelle — ferait taire tous les rendus le jour où la détection
/// régresse : le vérificateur partagerait le bug. C'est l'oracle de
/// `cmd/svarog/tests/probe.rs`.
fn ffmpeg_installed() -> bool {
    ["ffmpeg", "ffprobe"].into_iter().all(|program| {
        process::Command::new(program)
            .arg("-version")
            .stdout(process::Stdio::null())
            .stderr(process::Stdio::null())
            .status()
            .is_ok()
    })
}

/// Les médias de `scripts/fixtures.sh`, comme `render` les cherche.
///
/// # Errors
///
/// Si les médias ne sont pas là : c'est une commande à lancer, pas un
/// poste nu — et le taire ferait passer le test pour joué.
fn fixtures_dir() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    );
    if !dir.join(PICTURES[0]).is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    Ok(dir)
}

/// Le générateur posé pour que son prochain identifiant soit `id` : c'est
/// par lui que l'import donne au fichier celui que le clip nomme.
fn generator_at(id: MediaId) -> Result<IdGen, Box<dyn StdError>> {
    let next = serde_json::to_string(&id)?;
    Ok(serde_json::from_str(&format!(r#"{{"next":{next}}}"#))?)
}

/// L'index qui dit où sont les médias que `timeline` nomme.
fn index_for(
    binaries: &FfmpegBinaries,
    timeline: &Timeline,
) -> Result<MediaIndex, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), PROBE_TIMEOUT);
    let dir = fixtures_dir()?;
    let mut pictures = PICTURES.into_iter();
    let mut index = MediaIndex::default();
    for track in timeline.tracks() {
        for clip in track.clips().values() {
            let name = pictures
                .next()
                .ok_or("plus de média de test pour ce clip")?;
            let imported =
                index.import(&prober, &mut generator_at(clip.media)?, &dir.join(name))?;
            assert_eq!(
                imported, clip.media,
                "{name} n'a pas pris l'identifiant du clip"
            );
        }
    }
    Ok(index)
}

/// La tâche : les deux clips de `simple_cut` en 1080p vers `output`.
fn job_on(binaries: &FfmpegBinaries, output: &Path) -> Result<RenderJob, Box<dyn StdError>> {
    let timeline = fixtures::simple_cut()?;
    let index = index_for(binaries, &timeline)?;
    let out = RenderOutput {
        path: output.to_path_buf(),
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: svarog_render::Fit::Exact,
    };
    Ok(RenderJob::new(
        Arc::new(timeline),
        Arc::new(index),
        out,
        None,
    )?)
}

/// Attend que ffmpeg ait posé des octets dans `output` : avant cela, il
/// n'y a pas de sortie partielle, et l'effacement ne prouverait rien.
fn wait_for_bytes(output: &Path) -> bool {
    let deadline = Instant::now() + DEADLINE;
    while Instant::now() < deadline {
        if fs::metadata(output).is_ok_and(|meta| meta.len() > 0) {
            return true;
        }
        thread::sleep(POLL);
    }
    false
}

/// Un fichier à soi dans le dossier temporaire du système.
fn temp_output(name: &str) -> PathBuf {
    std::env::temp_dir().join(format!("svarog-cli-{}-{name}.mp4", std::process::id()))
}

/// Ce que seul un vrai ffmpeg prouve : arrêté en route, il ne laisse pas
/// sa sortie partielle sur le disque.
#[test]
fn a_cancelled_ffmpeg_leaves_no_partial_file() -> TestResult {
    if !ffmpeg_installed() {
        eprintln!("rendu non éprouvé : ffmpeg ou ffprobe absent du PATH");
        return Ok(());
    }
    let config = svarog_platform::config::Config::default();
    let engine = engine::start(&config)?;
    // La même détection que `probe` : la file a déjà la sienne, mais
    // l'index des médias de fixture a besoin de `ffprobe`.
    let binaries = crate::ffmpeg::binaries(&config)?;
    let output = temp_output("cancel");
    let _ = fs::remove_file(&output); // Un reste d'une exécution précédente.
    let id = engine.queue().submit(job_on(&binaries, &output)?);
    assert!(
        wait_for_bytes(&output),
        "ffmpeg n'a rien écrit : il n'y a pas de sortie partielle à effacer"
    );
    // Ce que fait le gestionnaire de signal, et rien d'autre.
    drop(engine.queue().cancel(id));
    let settled = follow(engine.queue(), id, &mut Reporter::on_stderr())?;
    assert!(
        matches!(settled, Outcome::Cancelled),
        "issue inattendue : {settled:?}"
    );
    assert!(
        !output.exists(),
        "la sortie partielle est restée : {}",
        output.display()
    );
    Ok(())
}
