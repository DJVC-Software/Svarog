//! La fin d'une génération ne passe jamais avant son début (SV-547).

use std::sync::Arc;
use std::sync::atomic::AtomicU32;
use std::time::Duration;

use svarog_timeline::{IdGen, MediaId};

use super::{Jobs, Status};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Combien de générations lancer : la course entre la fin d'une tâche
/// immédiate et son début se voit en quelques dizaines sur plusieurs fils.
const TRIES: usize = 2000;

/// LE CRITÈRE : des tâches qui finissent aussitôt, lancées sur un
/// exécuteur à plusieurs fils, ne restent jamais « en cours ».
#[test]
fn a_job_that_ends_at_once_is_never_left_running() -> TestResult {
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(4)
        .build()?;
    let jobs = Arc::new(Jobs::default());
    let mut ids = IdGen::new();
    let mut launched: Vec<MediaId> = Vec::new();
    for _ in 0..TRIES {
        let id: MediaId = ids.fresh()?;
        let ending = Arc::clone(&jobs);
        jobs.launch(id, "clé".to_owned(), || {
            let task = runtime.spawn(async move {
                ending.finish(id, "clé", Some("indisponible".to_owned()));
            });
            (Arc::new(AtomicU32::new(0)), task.abort_handle())
        });
        launched.push(id);
    }
    std::thread::sleep(Duration::from_millis(200));
    let stuck = launched
        .iter()
        .filter(|id| matches!(jobs.status(**id), Some(Status::Generating { .. })))
        .count();
    assert_eq!(stuck, 0, "{stuck} générations restées en cours sur {TRIES}");
    Ok(())
}
