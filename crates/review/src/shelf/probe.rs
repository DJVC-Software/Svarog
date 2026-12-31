//! La durée de chaque fichier de la bibliothèque, lue par ffprobe.
//!
//! **Hors du fil de la fenêtre** : sonder cent fichiers prend des
//! secondes, et la fenêtre se dessine pendant ce temps. Les fichiers qu'une
//! relecture découvre partent ensemble à un fil, qui les sonde l'un après
//! l'autre et rend chaque durée par une file ; la fenêtre la lit à l'image
//! suivante. Un fichier n'est sondé qu'une fois : sa durée, ou son absence
//! pour ce que ffprobe ne lit pas, reste connue.
//!
//! **Le processus prend un tableau d'arguments**, jamais un shell. Sans
//! ffprobe, aucune durée ne se montre, et rien d'autre ne change.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::sync::mpsc::{self, Receiver, Sender};
use std::thread;

use egui::Context;

/// Les durées connues, et le fil qui sonde celles qui manquent.
#[derive(Debug)]
pub(super) struct Durations {
    program: PathBuf,
    known: HashMap<PathBuf, Option<f64>>,
    asked: HashSet<PathBuf>,
    sender: Sender<(PathBuf, Option<f64>)>,
    receiver: Receiver<(PathBuf, Option<f64>)>,
}

impl Durations {
    /// Les durées que `program`, un ffprobe, lit.
    pub(super) fn new(program: PathBuf) -> Self {
        let (sender, receiver) = mpsc::channel();
        Self {
            program,
            known: HashMap::new(),
            asked: HashSet::new(),
            sender,
            receiver,
        }
    }

    /// Les fichiers de `paths` jamais sondés partent au fil ; `ctx` est
    /// réveillé à chaque durée lue.
    pub(super) fn ask(&mut self, paths: &[PathBuf], ctx: &Context) {
        let fresh: Vec<PathBuf> = paths
            .iter()
            .filter(|path| self.asked.insert((*path).clone()))
            .cloned()
            .collect();
        if fresh.is_empty() {
            return;
        }
        let (program, sender, ctx) = (self.program.clone(), self.sender.clone(), ctx.clone());
        thread::spawn(move || {
            for path in fresh {
                let seconds = probe(&program, &path);
                if sender.send((path, seconds)).is_err() {
                    return;
                }
                ctx.request_repaint();
            }
        });
    }

    /// La durée de `path` à l'écran, en minutes et secondes ; `None` tant
    /// qu'elle n'est pas lue, ou pour un fichier sans durée.
    pub(super) fn shown(&mut self, path: &Path) -> Option<String> {
        self.known.extend(self.receiver.try_iter());
        self.known.get(path).copied().flatten().map(clock)
    }
}

/// La durée de `path` en secondes, telle que ffprobe la lit du conteneur.
fn probe(program: &Path, path: &Path) -> Option<f64> {
    let output = Command::new(program)
        .args(["-v", "error", "-show_entries", "format=duration"])
        .args(["-of", "default=noprint_wrappers=1:nokey=1"])
        .arg(path)
        .stdin(Stdio::null())
        .stderr(Stdio::null())
        .output()
        .ok()?;
    let text = String::from_utf8(output.stdout).ok()?;
    let seconds: f64 = text.trim().parse().ok()?;
    (output.status.success() && seconds.is_finite() && seconds > 0.0).then_some(seconds)
}

/// `seconds` en `m:ss`, arrondi à la seconde ; `h:mm:ss` au-delà d'une
/// heure.
fn clock(seconds: f64) -> String {
    // Affichage seulement (docs/INGENIERIE.md § 2.3) : la durée ne revient
    // jamais au serveur, qui sonde lui-même ce qu'il importe.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "une durée positive et finie, sondée, tient en u64"
    )]
    let total = seconds.round() as u64;
    let (hours, minutes, rest) = (total / 3_600, total / 60 % 60, total % 60);
    if hours > 0 {
        format!("{hours}:{minutes:02}:{rest:02}")
    } else {
        format!("{minutes}:{rest:02}")
    }
}

#[cfg(test)]
mod tests {
    use std::path::{Path, PathBuf};
    use std::time::{Duration, Instant};

    use egui::Context;

    use super::{Durations, clock};

    #[test]
    fn a_duration_reads_in_minutes_and_seconds_rounded() {
        assert_eq!(clock(83.6), "1:24");
        assert_eq!(clock(4.2), "0:04");
        assert_eq!(clock(3_725.0), "1:02:05");
    }

    /// `echo` tient lieu de ffprobe : il écrit ses arguments, qui ne se
    /// lisent pas en nombre. La mutation qu'elle tue : une sortie illisible
    /// montrée comme une durée nulle.
    #[test]
    fn what_the_prober_does_not_read_as_a_number_shows_no_duration() {
        let mut durations = Durations::new(PathBuf::from("echo"));
        let path = Path::new("/b/Musique/basse.wav");
        durations.ask(&[path.to_path_buf()], &Context::default());
        let start = Instant::now();
        while !durations.known.contains_key(path) && start.elapsed() < Duration::from_secs(2) {
            let _ = durations.shown(path);
            std::thread::sleep(Duration::from_millis(10));
        }
        assert!(durations.known.contains_key(path), "jamais sondé");
        assert_eq!(durations.shown(path), None);
    }
}
