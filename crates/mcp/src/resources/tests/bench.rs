//! Le banc de la ressource du projet : ce que sa lecture retient du verrou
//! du projet, et ce qu'elle pèse, sur `fixtures::large(1_000)` et
//! `fixtures::large(10_000)`.
//!
//! **Versé au dépôt et `#[ignore]`**, comme le banc de SV-240
//! (`cmd/svarog-mcp/tests/review/contention.rs`) : il mesure un poste, pas
//! un contrat, et ses chiffres vont au document, jamais dans un `assert`.
//! On le joue à la main, en profil `release` :
//!
//! ```text
//! cargo nextest run --cargo-profile release -p svarog-mcp \
//!     -E 'test(resource_bench)' --run-ignored only --no-capture
//! ```
//!
//! Deux colonnes par taille, [`RUNS`] lectures chacune. « verrou »
//! chronomètre la lecture appelée en direct, sans protocole : la prise du
//! verrou, l'écriture du texte sous lui, et rien d'autre ; c'est ce
//! qu'un appel de l'agent attendrait au pire derrière elle. « session »
//! chronomètre `resources/read` par une session en mémoire : la même
//! lecture, plus `rmcp`, le tube et l'analyse du JSON par l'épreuve.
//!
//! Il n'asserte qu'un contrat : la lecture porte toute la timeline.

#![allow(clippy::print_stdout, reason = "un banc écrit ses chiffres")]

use std::time::{Duration, Instant};

use rmcp::model::ResourceContents;
use svarog_timeline::fixtures;

use super::super::read;
use super::*;

/// Les tailles mesurées, en clips sur une piste.
const SIZES: [usize; 2] = [1_000, 10_000];

/// Les lectures par colonne.
const RUNS: usize = 50;

/// Ce qu'une taille a donné.
struct Measured {
    clips: usize,
    bytes: usize,
    locked: Vec<Duration>,
    session: Vec<Duration>,
}

/// Le texte d'une lecture appelée en direct, chronométrée.
fn timed_read(server: &SvarogServer) -> Result<(usize, Duration), Box<dyn StdError>> {
    let at = Instant::now();
    let read = read(server, URI)?;
    let elapsed = at.elapsed();
    match read.contents.as_slice() {
        [ResourceContents::TextResourceContents { text, .. }] => Ok((text.len(), elapsed)),
        _ => Err("un seul contenu texte attendu".into()),
    }
}

/// [`RUNS`] lectures de chaque sorte sur `fixtures::large(clips)`.
async fn measure(clips: usize) -> Result<Measured, Box<dyn StdError>> {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("banc.svarog");
    testing::written(&path, "Banc", fixtures::large(clips)?)?;
    let server = testing::server(workspace.path())?;
    let mut session = opened(&server, &path).await?;
    let state = current(&mut session).await?;
    let timeline: Timeline = serde_json::from_value(state["timeline"].clone())?;
    let read = timeline
        .tracks()
        .first()
        .map_or(0, |track| track.clips().len());
    assert_eq!(read, clips, "la lecture porte toute la timeline");
    let mut measured = Measured {
        clips,
        bytes: 0,
        locked: Vec::new(),
        session: Vec::new(),
    };
    for _ in 0..RUNS {
        let (bytes, elapsed) = timed_read(&server)?;
        measured.bytes = bytes;
        measured.locked.push(elapsed);
        let at = Instant::now();
        session.resource(URI).await?;
        measured.session.push(at.elapsed());
    }
    session.end().await?;
    Ok(measured)
}

/// La médiane, le 95ᵉ centile et le maximum de `samples`, en
/// millisecondes.
fn spread(samples: &mut [Duration]) -> String {
    samples.sort();
    let at = |rank: usize| {
        let index = (samples.len().saturating_sub(1)) * rank / 100;
        samples
            .get(index)
            .map_or(f64::NAN, |sample| sample.as_secs_f64() * 1e3)
    };
    format!("{:.2} | {:.2} | {:.2}", at(50), at(95), at(100))
}

/// LE BANC : chaque taille, puis le tableau.
#[tokio::test]
#[ignore = "banc : il mesure un poste, et ses chiffres vont au document"]
async fn resource_bench_of_the_lock_held_and_the_bytes_read() -> TestResult {
    let mut rows = Vec::new();
    for clips in SIZES {
        rows.push(measure(clips).await?);
    }
    println!("\n| clips | octets | verrou : médiane | p95 | max | session : médiane | p95 | max |");
    println!("|---|---|---|---|---|---|---|---|");
    for row in &mut rows {
        let locked = spread(&mut row.locked);
        let session = spread(&mut row.session);
        println!("| {} | {} | {locked} | {session} |", row.clips, row.bytes);
    }
    println!("\n{RUNS} lectures par colonne, en millisecondes");
    Ok(())
}
