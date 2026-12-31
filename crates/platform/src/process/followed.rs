//! Un processus suivi ([`Command::start`](super::Command::start)) et tout
//! ce qu'il a lancé : arrêtés ensemble, attendus ensemble.
//!
//! **Pourquoi l'arbre, et pas l'enfant seul.** Le programme lancé n'est
//! pas toujours celui qui travaille. Le `ffmpeg.exe` que Chocolatey pose
//! sur le `PATH` est un lanceur qui démarre le vrai ffmpeg et l'attend ;
//! le tuer seul laisse le vrai ffmpeg écrire. C'est ce que le runner
//! Windows de la CI publique a montré (SV-517) : la sortie d'un rendu
//! annulé restée sur le disque, et des flux encore ouverts après la fin
//! du test (`LEAK` de nextest), un processus ayant survécu à son
//! lanceur. Sous Windows, l'enfant naît donc dans un objet de
//! tâche, que ses descendants rejoignent et qui se termine d'un bloc ;
//! sous Unix, il fonde un groupe de processus, que `SIGKILL` atteint en
//! entier.
//!
//! **Le Ctrl-C du terminal ne l'atteint pas** : un processus suivi ne
//! s'arrête que par la demande de son appelant, qui est seul à savoir ce
//! qu'il faut effacer derrière. Le groupe à soi y suffit sous Unix ; sous
//! Windows, c'est `CREATE_NEW_PROCESS_GROUP`, que l'objet de tâche reprend
//! dans ses propres drapeaux.

use std::io;
use std::process::ExitStatus;

use process_wrap::tokio::{ChildWrapper, CommandWrap, KillOnDrop};
use tokio::process::{ChildStderr, ChildStdout};

/// Un processus suivi : l'enfant lancé, et ce qu'il a lancé à son tour.
#[derive(Debug)]
pub struct Followed(Box<dyn ChildWrapper>);

impl Followed {
    /// Lance `command` hors du groupe de l'appelant, ses descendants
    /// rattachés à lui.
    pub(super) fn spawn(command: tokio::process::Command) -> io::Result<Self> {
        let mut wrapped = CommandWrap::from(command);
        // Si le suivi est abandonné, l'arbre ne lui survit pas.
        wrapped.wrap(KillOnDrop);
        detach(&mut wrapped);
        wrapped.spawn().map(Self)
    }

    /// L'identifiant de l'enfant ; `None` une fois attendu jusqu'au bout.
    #[must_use]
    pub fn id(&self) -> Option<u32> {
        self.0.id()
    }

    /// La sortie standard, à qui la lit ; `None` une fois prise.
    pub fn take_stdout(&mut self) -> Option<ChildStdout> {
        self.0.stdout().take()
    }

    /// La sortie d'erreur, à qui la lit ; `None` une fois prise.
    pub fn take_stderr(&mut self) -> Option<ChildStderr> {
        self.0.stderr().take()
    }

    /// Attend la fin de l'enfant, puis celle de ses descendants.
    ///
    /// # Errors
    ///
    /// Celle du système, si l'attente échoue.
    pub async fn wait(&mut self) -> io::Result<ExitStatus> {
        self.0.wait().await
    }

    /// Arrête l'enfant et ses descendants, et attend qu'ils soient tous
    /// sortis : rien de ce qu'ils tenaient ouvert ne l'est plus ensuite.
    ///
    /// # Errors
    ///
    /// Celle du système, si l'arrêt ou l'attente échoue.
    pub async fn kill(&mut self) -> io::Result<()> {
        Box::into_pin(self.0.kill()).await
    }
}

/// Un groupe de processus dont l'enfant est le chef.
#[cfg(unix)]
fn detach(wrapped: &mut CommandWrap) {
    wrapped.wrap(process_wrap::tokio::ProcessGroup::leader());
}

/// Un objet de tâche, et un groupe de console à soi.
#[cfg(windows)]
fn detach(wrapped: &mut CommandWrap) {
    use process_wrap::tokio::{CreationFlags, JobObject};
    use windows::Win32::System::Threading::CREATE_NEW_PROCESS_GROUP;
    wrapped.wrap(CreationFlags(CREATE_NEW_PROCESS_GROUP));
    wrapped.wrap(JobObject);
}
