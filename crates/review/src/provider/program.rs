//! Un programme du poste, cherché dans le `PATH` comme un terminal le
//! ferait, et lancé sans shell : un tableau d'arguments, l'entrée écrite
//! sur son stdin, sa sortie lue, sous un délai.
//!
//! **Un secret ne passe jamais en argument** : la ligne de commande d'un
//! processus se lit dans `/proc` par tout compte du poste. Il passe par
//! l'entrée standard.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};
use std::process::Stdio;
use std::time::Duration;

use tokio::io::AsyncWriteExt;
use tokio::process::Command;

/// Ce qu'un programme a rendu.
#[derive(Debug)]
pub(crate) struct Ran {
    pub success: bool,
    pub stdout: Vec<u8>,
    pub stderr: String,
}

/// Le chemin de `name` dans le `PATH`, s'il y est.
pub(crate) fn find(name: &str) -> Option<PathBuf> {
    let path = std::env::var_os("PATH")?;
    std::env::split_paths(&path)
        .map(|dir| dir.join(name))
        .find(|candidate| candidate.is_file())
}

/// Lance `program` avec `args`, écrit `input` sur son entrée, et attend
/// sa fin au plus `patience`.
///
/// # Errors
///
/// Le lancement, l'écriture, la lecture, ou le délai passé.
pub(crate) async fn run(
    program: &Path,
    args: &[&OsStr],
    input: &[u8],
    patience: Duration,
) -> std::io::Result<Ran> {
    let mut child = Command::new(program)
        .args(args)
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .kill_on_drop(true)
        .spawn()?;
    if let Some(mut stdin) = child.stdin.take() {
        stdin.write_all(input).await?;
        // Lâché, le stdin se ferme : le programme lit sa fin.
        drop(stdin);
    }
    let output = tokio::time::timeout(patience, child.wait_with_output())
        .await
        .map_err(|_| std::io::Error::new(std::io::ErrorKind::TimedOut, "aucune réponse"))??;
    Ok(Ran {
        success: output.status.success(),
        stdout: output.stdout,
        stderr: String::from_utf8_lossy(&output.stderr).trim().to_owned(),
    })
}
