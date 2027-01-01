//! Le haut-parleur (SV-366, SV-469) : un programme qui joue le PCM 16
//! bits stéréo à 48 kHz qu'il lit sur son entrée, `ffplay` sans fenêtre
//! d'ordinaire.
//!
//! **Le son lui arrive déjà mixé, au compte-gouttes** : la fenêtre ne lui
//! écrit que ce qui doit sonner dans les [`LEAD`](super::live) prochaines
//! millisecondes. `ffplay` lirait sans fin tout ce qu'on lui donne, plus
//! d'une seconde d'avance dans ses files : un changement s'entendrait
//! d'autant plus tard. Ses options lui retirent ce qu'il peut garder en
//! amont (`nobuffer`, sonde minimale).
//!
//! **Il dit quand il est prêt** : `ffplay` met une ou deux dizaines de
//! centièmes de seconde à ouvrir la sortie du poste. Ce qui lui serait
//! écrit pendant ce temps resterait devant tout le reste, et retarderait
//! chaque changement d'autant. Il écrit, au niveau `verbose`, la ligne de
//! son graphe audio (`ffplay_abuffer`) juste avant d'ouvrir la sortie :
//! l'horloge du mix part là. Un programme qui ne dit rien part tout de
//! suite ; un `ffplay` qui ne l'écrirait plus part au bout de
//! [`PATIENCE`], un peu plus tard qu'il ne faudrait.
//!
//! **Il tombe avec ce qu'il a lancé** (SV-528). Comme le décodeur, il naît
//! dans un arbre ([`Tree`]) : le `ffmpeg` du `PATH` peut n'être que le
//! lanceur de Chocolatey, et tué seul, il laissait le vrai ffmpeg écrire
//! son fichier après la fin de la lecture (erreur 32 sous Windows). Sa
//! sortie standard, où il n'écrit rien, est un tube pour ce seul signe :
//! l'arrêt la lit jusqu'au départ du dernier processus qui en a hérité.

use std::ffi::OsString;
use std::io::{self, BufRead, BufReader};
use std::path::PathBuf;
use std::process::{ChildStdin, Command, Stdio};
use std::sync::mpsc::{self, Receiver};
use std::thread;
use std::time::Duration;

use svarog_platform::process::Tree;

/// Ce qu'on attend au plus le signe d'un haut-parleur prêt.
pub(super) const PATIENCE: Duration = Duration::from_secs(2);

/// Ce qui joue le son : un programme qui lit sur son entrée du PCM 16 bits
/// signé, stéréo, à 48 kHz.
#[derive(Debug, Clone)]
pub struct Speaker {
    program: PathBuf,
    args: Vec<OsString>,
    /// Ce qu'il écrit sur sa sortie d'erreur une fois prêt ; `None`, il
    /// l'est dès son lancement.
    ready: Option<&'static str>,
}

/// Un haut-parleur lancé : le processus, son entrée, et ce qui dira qu'il
/// est prêt.
pub(super) struct Launched {
    pub(super) child: Tree,
    pub(super) input: ChildStdin,
    pub(super) ready: Receiver<()>,
}

impl Speaker {
    /// `ffplay`, sans fenêtre, qui se ferme à la fin du son.
    #[must_use]
    pub fn ffplay(program: PathBuf) -> Self {
        let args = [
            "-nodisp",
            "-autoexit",
            "-nostats",
            "-hide_banner",
            "-loglevel",
            "verbose",
            "-fflags",
            "nobuffer",
            "-probesize",
            "32",
            "-analyzeduration",
            "0",
            "-f",
            "s16le",
            "-sample_rate",
            "48000",
            "-ch_layout",
            "stereo",
            "-i",
            "pipe:0",
        ];
        Self {
            program,
            args: args.into_iter().map(OsString::from).collect(),
            ready: Some("ffplay_abuffer"),
        }
    }

    /// `program` lancé avec `args`, le PCM sur son entrée, prêt dès son
    /// lancement.
    #[must_use]
    pub const fn new(program: PathBuf, args: Vec<OsString>) -> Self {
        Self {
            program,
            args,
            ready: None,
        }
    }

    /// Le haut-parleur lancé.
    ///
    /// # Errors
    ///
    /// Ce qui a empêché de le lancer : le programme absent, d'ordinaire.
    pub(super) fn launch(&self) -> io::Result<Launched> {
        let errors = if self.ready.is_some() {
            Stdio::piped()
        } else {
            Stdio::null()
        };
        let mut command = Command::new(&self.program);
        command
            .args(&self.args)
            .stdin(Stdio::piped())
            .stdout(Stdio::piped())
            .stderr(errors);
        let mut child = Tree::spawn(command)?;
        let (said, ready) = mpsc::channel();
        match (self.ready, child.take_stderr()) {
            (Some(marker), Some(errors)) => {
                thread::Builder::new()
                    .name("lecture-haut-parleur".to_owned())
                    .spawn(move || watch(errors, marker, &said))?;
            }
            // Sans signe à attendre, il est prêt ; la file reste ouverte
            // tant que `said` vit, et `said` tombe ici : le message passe
            // avant.
            _ => {
                let _ = said.send(());
            }
        }
        let Some(input) = child.take_stdin() else {
            let _ = child.kill();
            return Err(io::Error::other("entrée du haut-parleur absente"));
        };
        Ok(Launched {
            child,
            input,
            ready,
        })
    }
}

/// La sortie d'erreur `errors` lue jusqu'au bout — un tube plein
/// arrêterait le haut-parleur —, `said` prévenu à la première ligne qui
/// porte `marker`.
fn watch(errors: impl io::Read, marker: &str, said: &mpsc::Sender<()>) {
    let mut told = false;
    for line in BufReader::new(errors).lines() {
        let Ok(line) = line else {
            return;
        };
        if !told && line.contains(marker) {
            // La lecture partie sans lui, personne n'attend plus.
            let _ = said.send(());
            told = true;
        }
    }
}
