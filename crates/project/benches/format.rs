//! L'écriture et la relecture d'un projet de dix mille clips : le banc du
//! budget « ouverture d'un projet de 10 000 clips < 200 ms » de
//! docs/INGENIERIE.md § 4.2, dont l'ADR 0005 cite la mesure sous « Coût
//! mesuré » et que SV-121 consigne dans `docs/perf/project.md`.
//!
//! Le projet porte [`fixtures::large`] à 10 000 clips, sans média ni
//! glossaire : ce que la timeline pèse, rien d'autre. `to_json` chronomètre
//! l'écriture canonique entière, valeur intermédiaire et tri compris ;
//! `from_json` la relecture typée, racine, version, puis invariants. La
//! taille du texte s'écrit en tête du rapport : elle fait partie de la
//! mesure, et c'est elle qui dit si le fichier reste à la taille d'une
//! description du montage.
//!
//! Aucun `unwrap` : ce que le domaine refuse remonte de `main`, et la
//! relecture est jouée une fois à blanc avant d'être chronométrée — un
//! refus arrête le banc au lieu d'être mesuré comme une lecture.

use std::hint::black_box;

use criterion::Criterion;
use svarog_project::{Project, ProjectMeta};
use svarog_timeline::fixtures;

/// Dix mille clips d'une seconde, `[0, 10 000)` s.
const CLIPS: usize = 10_000;

/// Ce qui empêche le banc de mesurer : la fixture ne se construit pas, ou
/// le projet ne s'écrit ou ne se relit pas.
#[derive(Debug, thiserror::Error)]
enum BenchError {
    #[error(transparent)]
    Timeline(#[from] svarog_timeline::Error),
    #[error(transparent)]
    Project(#[from] svarog_project::Error),
    #[error("large({CLIPS}) en JSON compact : {0}")]
    Compact(#[source] serde_json::Error),
}

/// Le projet de dix mille clips, aux dates fixées : le texte ne dépend
/// que de la fixture.
fn large() -> Result<Project, svarog_timeline::Error> {
    let metadata = ProjectMeta {
        name: "Grand".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    Ok(Project::new(metadata, fixtures::large(CLIPS)?))
}

/// La taille du texte canonique, et celle du même projet écrit compact
/// par serde : ce que l'indentation et les sauts de ligne coûtent.
#[expect(
    clippy::print_stdout,
    reason = "le rapport d'un banc est le texte du terminal, que `just bench` journalise"
)]
fn report_size(project: &Project, json: &str) -> Result<(), BenchError> {
    let compact = serde_json::to_string(project).map_err(BenchError::Compact)?;
    println!(
        "large({CLIPS}) : {} octets sur {} lignes, {} octets compact",
        json.len(),
        json.lines().count(),
        compact.len()
    );
    Ok(())
}

fn main() -> Result<(), BenchError> {
    let project = large()?;
    let json = project.to_json()?;
    Project::from_json(&json)?;
    report_size(&project, &json)?;
    let mut criterion = Criterion::default().configure_from_args();
    criterion.bench_function("to_json", |bencher| {
        bencher.iter(|| black_box(&project).to_json());
    });
    criterion.bench_function("from_json", |bencher| {
        bencher.iter(|| Project::from_json(black_box(&json)));
    });
    criterion.final_summary();
    Ok(())
}
