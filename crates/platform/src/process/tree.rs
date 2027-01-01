//! Un processus lancé hors de tokio, et tout ce qu'il a lancé : arrêtés
//! ensemble.
//!
//! C'est [`Followed`](super::Followed) pour un fil qui n'a pas
//! d'exécuteur, comme le décodeur et le haut-parleur de la lecture. Même
//! raison (SV-517) : le `ffmpeg.exe` de Chocolatey n'est qu'un lanceur, et
//! le tuer seul laisse le vrai ffmpeg lire ou écrire ses fichiers. Sous
//! Windows, l'enfant naît dans un objet de tâche, terminé d'un bloc ; sous
//! Unix, il fonde un groupe de processus, que `SIGKILL` atteint en entier.
//!
//! **L'arrêt rend la main quand plus rien ne tient la sortie.** L'attente
//! de l'objet de tâche de `process-wrap` 10 rend la main au premier
//! message de son port, sans attendre qu'il soit vide (`released.rs`).
//! La sortie standard, elle, ne se ferme qu'au départ du dernier processus
//! qui en a hérité : l'arbre la garde, et son arrêt la lit jusqu'au bout.
//! Qui ne la lit pas la demande quand même en tube, pour ce seul signe.

use std::io;
use std::process::{ChildStderr, ChildStdin, ChildStdout, Command};

use process_wrap::std::{ChildWrapper, CommandWrap};

/// Un arbre de processus lancé.
#[derive(Debug)]
pub struct Tree(Box<dyn ChildWrapper>);

impl Tree {
    /// Lance `command`, ses descendants rattachés à lui.
    ///
    /// # Errors
    ///
    /// Celle du système, si le lancement échoue.
    pub fn spawn(command: Command) -> io::Result<Self> {
        let mut wrapped = CommandWrap::from(command);
        detach(&mut wrapped);
        wrapped.spawn().map(Self)
    }

    /// La sortie standard, à lire ; elle reste à l'arbre, qui la lit
    /// jusqu'au bout à l'arrêt. `None` sans tube.
    pub fn stdout(&mut self) -> Option<&mut ChildStdout> {
        self.0.stdout().as_mut()
    }

    /// L'entrée standard, à qui l'écrit ; `None` une fois prise.
    pub fn take_stdin(&mut self) -> Option<ChildStdin> {
        self.0.stdin().take()
    }

    /// La sortie d'erreur, à qui la lit ; `None` une fois prise.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.0.stderr().take()
    }

    /// Arrête l'enfant et ses descendants, attend l'enfant, puis lit la
    /// sortie standard jusqu'à sa fin : aucun processus de l'arbre qui en
    /// a hérité ne vit plus quand l'arrêt rend la main.
    ///
    /// # Errors
    ///
    /// Celle du système, si l'attente échoue ; la sortie est lue quand
    /// même.
    pub fn kill(&mut self) -> io::Result<()> {
        if self.0.try_wait()?.is_none() {
            // Sorti entre les deux, l'enfant n'a plus rien à tuer : l'erreur
            // le dit, et l'attente qui suit le relève quand même, sans quoi
            // il resterait zombie.
            let _ = self.0.start_kill();
        }
        let waited = self.0.wait().map(drop);
        if let Some(out) = self.0.stdout().as_mut() {
            // Tout l'arbre est tué : ce qui reste se lit d'un trait. Une
            // lecture en échec dit la même fin que la fin du flux.
            let _ = io::copy(out, &mut io::sink());
        }
        waited
    }
}

/// Un groupe de processus dont l'enfant est le chef.
#[cfg(unix)]
fn detach(wrapped: &mut CommandWrap) {
    wrapped.wrap(process_wrap::std::ProcessGroup::leader());
}

/// Un objet de tâche, et un groupe de console à soi.
#[cfg(windows)]
fn detach(wrapped: &mut CommandWrap) {
    use process_wrap::std::{CreationFlags, JobObject};
    use windows::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
    wrapped.wrap(CreationFlags(CREATE_NEW_PROCESS_GROUP));
    wrapped.wrap(JobObject);
}
