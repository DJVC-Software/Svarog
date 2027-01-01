//! Un processus lancé hors de tokio, et tout ce qu'il a lancé : arrêtés
//! ensemble.
//!
//! C'est [`Followed`](super::Followed) pour un fil qui n'a pas
//! d'exécuteur, comme le décodeur de la lecture. Même raison (SV-517) :
//! le `ffmpeg.exe` de Chocolatey n'est qu'un lanceur, et le tuer seul
//! laisse le vrai ffmpeg lire ou écrire ses fichiers. Sous Windows,
//! l'enfant naît dans un objet de tâche, terminé d'un bloc ; sous Unix,
//! il fonde un groupe de processus, que `SIGKILL` atteint en entier.
//!
//! **L'arrêt n'attend que l'enfant** : l'attente de l'objet de tâche de
//! `process-wrap` 10 rend la main au premier message de son port, sans
//! attendre qu'il soit vide (`released.rs`). Qui doit savoir que plus rien
//! ne tient un fichier lit la sortie de l'arbre jusqu'au bout : elle ne se
//! ferme qu'au départ du dernier processus qui en a hérité.

use std::io;
use std::process::{ChildStdout, Command};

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

    /// La sortie standard, à qui la lit ; `None` une fois prise.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.0.stdout().take()
    }

    /// Arrête l'enfant et ses descendants, et attend l'enfant ; déjà
    /// sorti, il est seulement attendu.
    ///
    /// # Errors
    ///
    /// Celle du système, si l'attente échoue.
    pub fn kill(&mut self) -> io::Result<()> {
        if self.0.try_wait()?.is_none() {
            // Sorti entre les deux, l'enfant n'a plus rien à tuer : l'erreur
            // le dit, et l'attente qui suit le relève quand même, sans quoi
            // il resterait zombie.
            let _ = self.0.start_kill();
        }
        self.0.wait().map(drop)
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
