//! La sonde d'un encodeur : une trame de `testsrc` encodée vers `-f null`
//! avec les réglages que la substitution lui donnera, sous un délai.
//!
//! `std::process` plutôt que `platform::process` : celui-ci est
//! asynchrone, et ce crate ne connaît pas tokio (`Cargo.toml`). Rien
//! n'est lu du processus — seul son code de sortie compte —, ses trois
//! flux vont à `null`, et aucun tuyau plein ne peut le bloquer. Le délai
//! se tient par `try_wait` à courts intervalles ; au-delà, le processus
//! est tué puis attendu, pour ne pas laisser de zombie. Aucun shell
//! (docs/INGENIERIE.md § 7) : un tableau d'arguments.

use std::fmt::{self, Display, Formatter};
use std::io;
use std::path::Path;
use std::process::{Child, Command, ExitStatus, Stdio};
use std::thread;
use std::time::{Duration, Instant};

use crate::domain::{Crf, RateControl};

use super::HardwareEncoder;

/// Une image petite mais au-dessus des minima que les encodeurs matériels
/// imposent — ils refusent les tout petits formats, et un refus de taille
/// passerait pour un encodeur absent. `rate=1` : une trame par seconde,
/// une seule demandée.
const TESTSRC: &str = "testsrc=size=320x240:rate=1";

/// La qualité de la sonde : celle que x264 prend par défaut, au milieu de
/// l'échelle. Ce n'est pas celle du rendu, seulement une valeur que chaque
/// table sait traduire.
const PROBE_CRF: Crf = match Crf::new(23) {
    Ok(crf) => crf,
    // Évalué à la compilation : un facteur hors bornes ici refuse le build.
    Err(_) => unreachable!(),
};

/// Un `try_wait` toutes les vingt millisecondes : dix fois plus fin que
/// ce qu'une sonde qui réussit met, sans occuper le processeur.
const POLL: Duration = Duration::from_millis(20);

/// Ce que la sonde a vu ; en `debug` dans le journal.
enum Outcome {
    Exited(ExitStatus),
    TimedOut(Duration),
    NotLaunched(io::Error),
    Unwaited(io::Error),
}

impl Display for Outcome {
    fn fmt(&self, f: &mut Formatter<'_>) -> fmt::Result {
        match self {
            Self::Exited(status) => write!(f, "terminé, {status}"),
            Self::TimedOut(timeout) => write!(f, "tué après {timeout:?}"),
            Self::NotLaunched(error) => write!(f, "non lancé : {error}"),
            Self::Unwaited(error) => write!(f, "lancé, attente en échec : {error}"),
        }
    }
}

/// `ffmpeg` encode-t-il une trame avec `encoder` et ses réglages, en moins
/// de `timeout` ?
pub(super) fn encodes_one_frame(
    ffmpeg: &Path,
    encoder: HardwareEncoder,
    timeout: Duration,
) -> bool {
    let started = Instant::now();
    let outcome = run(ffmpeg, encoder, timeout);
    let duration_ms = started.elapsed().as_millis();
    tracing::debug!(encoder = encoder.name(), %outcome, duration_ms, "sonde d'encodeur");
    matches!(outcome, Outcome::Exited(status) if status.success())
}

fn run(ffmpeg: &Path, encoder: HardwareEncoder, timeout: Duration) -> Outcome {
    let mut command = Command::new(ffmpeg);
    command
        .args(["-hide_banner", "-nostdin", "-v", "error"])
        .args(["-f", "lavfi", "-i", TESTSRC, "-frames:v", "1"])
        .args(encoder.video_args(RateControl::Crf(PROBE_CRF)))
        .args(["-f", "null", "-"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => return Outcome::NotLaunched(error),
    };
    match wait_within(&mut child, timeout) {
        Ok(Some(status)) => Outcome::Exited(status),
        Ok(None) => Outcome::TimedOut(timeout),
        Err(error) => Outcome::Unwaited(error),
    }
}

/// `None` : le délai est passé, le processus a été tué et attendu.
fn wait_within(child: &mut Child, timeout: Duration) -> io::Result<Option<ExitStatus>> {
    let deadline = Instant::now() + timeout;
    loop {
        if let Some(status) = child.try_wait()? {
            return Ok(Some(status));
        }
        if Instant::now() >= deadline {
            child.kill()?;
            child.wait()?;
            return Ok(None);
        }
        thread::sleep(POLL);
    }
}
