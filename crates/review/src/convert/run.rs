//! Le processus yt-dlp d'une conversion : lancé avec un tableau
//! d'arguments, suivi par un fil qui lit sa sortie ligne à ligne, arrêtable
//! à tout moment. La fenêtre ne lit que l'état partagé, jamais le
//! processus : une conversion lente ne retient aucune image.

use std::io::{BufRead, BufReader, Read};
use std::path::PathBuf;
use std::process::{Child, ChildStdout, Command, Stdio};
use std::sync::{Arc, Mutex, PoisonError};
use std::thread;

use egui::Context;

use super::link::Link;
use super::ytdlp;

/// Où en est une conversion.
#[derive(Debug, Clone, PartialEq)]
pub enum JobState {
    /// En cours, la part faite entre 0 et 1.
    Running(f32),
    /// Le fichier rendu.
    Done(PathBuf),
    /// Ce qui l'a fait échouer, en clair.
    Failed(String),
    /// Arrêtée à la demande.
    Stopped,
}

/// Une conversion lancée.
#[derive(Debug)]
pub struct Job {
    pub link: Link,
    state: Arc<Mutex<JobState>>,
    child: Arc<Mutex<Option<Child>>>,
}

impl Job {
    /// Son état à cet instant.
    #[must_use]
    pub fn state(&self) -> JobState {
        lock(&self.state).clone()
    }

    /// L'arrête, si elle est en cours ; le fil de lecture constate la fin.
    pub fn stop(&self) {
        if let Some(child) = lock(&self.child).as_mut() {
            *lock(&self.state) = JobState::Stopped;
            // Déjà fini, le processus ne se tue plus : rien à dire.
            let _ = child.kill();
        }
    }
}

/// Ce qui lance les conversions : le programme yt-dlp et le dossier où
/// elles se rangent.
#[derive(Debug, Clone)]
pub struct Runner {
    program: PathBuf,
    folder: PathBuf,
}

impl Runner {
    /// Les conversions par `program`, rangées dans `folder`.
    #[must_use]
    pub const fn new(program: PathBuf, folder: PathBuf) -> Self {
        Self { program, folder }
    }

    /// Le dossier où les conversions se rangent.
    #[must_use]
    pub fn folder(&self) -> &std::path::Path {
        &self.folder
    }

    /// Lance la conversion de `link`, le son seul si `audio` ; `ctx` est
    /// réveillé à chaque avancée.
    #[must_use]
    pub fn start(&self, link: Link, audio: bool, ctx: Context) -> Job {
        let state = Arc::new(Mutex::new(JobState::Running(0.0)));
        let child = Arc::new(Mutex::new(None));
        let job = Job {
            link,
            state: Arc::clone(&state),
            child: Arc::clone(&child),
        };
        let spawned = std::fs::create_dir_all(&self.folder).and_then(|()| {
            Command::new(&self.program)
                .args(ytdlp::arguments(&job.link, &self.folder, audio))
                .stdin(Stdio::null())
                .stdout(Stdio::piped())
                .stderr(Stdio::piped())
                .spawn()
        });
        match spawned {
            Ok(mut process) => {
                let out = process.stdout.take();
                let err = process.stderr.take();
                *lock(&child) = Some(process);
                let watch = Watch { state, child, ctx };
                thread::spawn(move || watch.run(out, err));
            }
            Err(error) => *lock(&state) = JobState::Failed(unstarted(&error)),
        }
        job
    }
}

/// Le fil qui suit un processus.
struct Watch {
    state: Arc<Mutex<JobState>>,
    child: Arc<Mutex<Option<Child>>>,
    ctx: Context,
}

impl Watch {
    fn run(self, out: Option<ChildStdout>, err: Option<impl Read + Send + 'static>) {
        // L'erreur se lit à part : un tube plein bloquerait yt-dlp.
        let errors = thread::spawn(move || last_line(err));
        let mut file = None;
        for line in out.map(BufReader::new).into_iter().flat_map(BufRead::lines) {
            let Ok(line) = line else { break };
            if let Some(part) = ytdlp::progress(&line) {
                self.set_running(part);
            } else if !line.trim().is_empty() {
                file = Some(PathBuf::from(line.trim()));
            }
        }
        let status = lock(&self.child).take().map(|mut child| child.wait());
        let error = errors.join().unwrap_or_default();
        let mut state = lock(&self.state);
        if *state != JobState::Stopped {
            *state = match (status, file) {
                (Some(Ok(code)), Some(file)) if code.success() => JobState::Done(file),
                _ => JobState::Failed(error.unwrap_or_else(|| "yt-dlp a échoué".to_owned())),
            };
        }
        self.ctx.request_repaint();
    }

    fn set_running(&self, part: f32) {
        let mut state = lock(&self.state);
        if matches!(*state, JobState::Running(_)) {
            *state = JobState::Running(part);
        }
        self.ctx.request_repaint();
    }
}

/// La dernière ligne d'erreur de yt-dlp, la plus parlante.
fn last_line(err: Option<impl Read>) -> Option<String> {
    let lines = err.map(BufReader::new).into_iter().flat_map(BufRead::lines);
    lines
        .map_while(Result::ok)
        .filter(|line| !line.trim().is_empty())
        .last()
        .map(|line| line.trim_start_matches("ERROR: ").to_owned())
}

/// Ce que dit un lancement manqué.
fn unstarted(error: &std::io::Error) -> String {
    if error.kind() == std::io::ErrorKind::NotFound {
        "yt-dlp n'est pas installé : `pip install --user yt-dlp`, ou le paquet yt-dlp".to_owned()
    } else {
        format!("yt-dlp ne se lance pas : {error}")
    }
}

/// Un verrou, même empoisonné : l'état reste lisible après un fil tombé.
fn lock<T>(mutex: &Mutex<T>) -> std::sync::MutexGuard<'_, T> {
    mutex.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use egui::Context;

    use super::{JobState, Runner};
    use crate::convert::link::Link;

    #[test]
    fn a_missing_ytdlp_fails_with_how_to_install_it() -> Result<(), Box<dyn std::error::Error>> {
        let folder = std::env::temp_dir().join("svarog-convert-missing");
        let runner = Runner::new(PathBuf::from("/nonexistent/yt-dlp"), folder);
        let job = runner.start(
            Link::parse("https://x.com/a/status/1")?,
            false,
            Context::default(),
        );
        let JobState::Failed(message) = job.state() else {
            return Err("la conversion devait échouer".into());
        };
        assert!(message.contains("pas installé"), "{message}");
        Ok(())
    }
}
#[cfg(test)]
mod live {
    use std::path::PathBuf;
    use std::time::{Duration, Instant};

    use super::{JobState, Runner};
    use crate::convert::link::Link;

    /// Hors ligne de la CI : le réseau et yt-dlp, vrais.
    #[test]
    #[ignore = "réseau et yt-dlp réels"]
    fn a_real_link_ends_as_a_file_in_the_folder() -> Result<(), Box<dyn std::error::Error>> {
        let folder = std::env::temp_dir().join("svarog-convert-live");
        let runner = Runner::new(PathBuf::from("yt-dlp"), folder.clone());
        let link = Link::parse("https://www.youtube.com/watch?v=jNQXAC9IVRw")?;
        let job = runner.start(link, false, egui::Context::default());
        let start = Instant::now();
        while matches!(job.state(), JobState::Running(_))
            && start.elapsed() < Duration::from_secs(120)
        {
            std::thread::sleep(Duration::from_millis(200));
        }
        let state = job.state();
        let JobState::Done(file) = state else {
            return Err(format!("{state:?}").into());
        };
        assert!(
            file.starts_with(&folder) && file.is_file(),
            "{}",
            file.display()
        );
        Ok(())
    }
}
