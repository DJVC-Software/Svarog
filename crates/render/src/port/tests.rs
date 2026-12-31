use std::error::Error as StdError;
use std::path::PathBuf;
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use svarog_media::MediaIndex;
use svarog_timeline::{Timecode, fixtures};

use crate::domain::{OutputPreset, Percent, RenderOutput};

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Garde chaque bloc reçu, dans l'ordre.
#[derive(Default)]
struct Recorder(Mutex<Vec<Progress>>);

impl ProgressSink for Recorder {
    fn progress(&self, progress: Progress) {
        // Un verrou empoisonné vient d'un test déjà en échec : rien à
        // ajouter à ce qu'il rapporte.
        if let Ok(mut seen) = self.0.lock() {
            seen.push(progress);
        }
    }
}

impl Cancel for AtomicBool {
    fn is_cancelled(&self) -> bool {
        self.load(Ordering::Acquire)
    }
}

/// La forme d'un adaptateur, sans processus : pousse un bloc à
/// l'origine, puis, à l'attente, un bloc à 100 ou l'annulation.
struct Immediate {
    /// L'instant zéro, construit avant le lancement : `start` n'a pas
    /// de variante pour un `Timecode` refusé, et n'en aura pas.
    origin: Timecode,
}

fn immediate() -> Result<Immediate, svarog_timeline::Error> {
    Ok(Immediate {
        origin: Timecode::new(0, 1)?,
    })
}

impl Renderer for Immediate {
    fn start(&self, launch: Launch) -> Result<RenderHandle, Error> {
        let Launch {
            job, sink, cancel, ..
        } = launch;
        let duration = job.timeline.duration();
        sink.progress(block(0, self.origin, Percent::new(0)?));
        Ok(RenderHandle::new(move || {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            sink.progress(block(125, duration, Percent::new(100)?));
            Ok(RenderResult {
                path: job.output.path,
                duration,
                elapsed: Duration::from_millis(40),
            })
        }))
    }
}

fn block(frame: u64, out_time: Timecode, percent: Percent) -> Progress {
    Progress {
        frame,
        fps: None,
        out_time,
        percent: Some(percent),
        speed: None,
    }
}

fn job() -> Result<RenderJob, Box<dyn StdError>> {
    let output = RenderOutput {
        path: PathBuf::from("final.mp4"),
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: crate::Fit::Exact,
    };
    let job = RenderJob::new(
        Arc::new(fixtures::simple_cut()?),
        Arc::new(MediaIndex::default()),
        output,
        None,
    )?;
    Ok(job)
}

/// Un lancement nommé `id`, sur le puits et l'annulation donnés.
fn launch(
    id: u64,
    sink: &Arc<Recorder>,
    cancel: &Arc<AtomicBool>,
) -> Result<Launch, Box<dyn StdError>> {
    Ok(Launch {
        id: RenderId(id),
        job: job()?,
        sink: Arc::clone(sink) as _,
        cancel: Arc::clone(cancel) as _,
    })
}

#[test]
fn the_port_is_shared_as_a_trait_object_and_the_handle_waits_for_the_outcome() -> TestResult {
    let renderer: Arc<dyn Renderer> = Arc::new(immediate()?);
    let sink = Arc::new(Recorder::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let handle = renderer.start(launch(12, &sink, &cancel)?)?;
    let result = handle.wait()?;
    assert_eq!(
        result,
        RenderResult {
            path: PathBuf::from("final.mp4"),
            duration: Timecode::new(5, 1)?,
            elapsed: Duration::from_millis(40),
        }
    );
    let seen = sink.0.lock().map_err(|error| error.to_string())?;
    assert_eq!(
        *seen,
        [
            block(0, Timecode::new(0, 1)?, Percent::new(0)?),
            block(125, Timecode::new(5, 1)?, Percent::new(100)?),
        ],
        "les blocs arrivent dans l'ordre, le dernier à 100"
    );
    Ok(())
}

#[test]
fn a_cancellation_requested_after_the_start_makes_the_wait_report_it() -> TestResult {
    let sink = Arc::new(Recorder::default());
    let cancel = Arc::new(AtomicBool::new(false));
    let handle = immediate()?.start(launch(1, &sink, &cancel)?)?;
    cancel.store(true, Ordering::Release);
    assert!(
        matches!(handle.wait(), Err(Error::Cancelled)),
        "l'annulation se lit entre deux blocs, pas au lancement"
    );
    let seen = sink.0.lock().map_err(|error| error.to_string())?;
    assert_eq!(seen.len(), 1, "aucun bloc ne suit l'annulation");
    Ok(())
}
