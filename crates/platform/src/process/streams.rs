//! Les trois flux d'un processus court pendant qu'il tourne : ce qu'on lui
//! écrit, et ce qu'il écrit sur ses deux sorties.
//!
//! **Les trois en même temps.** Un tuyau plein bloque l'enfant : lire
//! stdout avant stderr le laisserait bloqué sur un stderr plein, et lui
//! écrire toute son entrée avant de lire ses sorties le laisserait bloqué
//! sur une sortie pleine pendant que l'écriture attend qu'il lise — ce
//! qu'un enfant fait dès qu'il commence à écrire avant d'avoir tout lu.

use std::io;

use tokio::io::{AsyncRead, AsyncReadExt, AsyncWriteExt};
use tokio::process::{Child, ChildStdin};

use super::Output;

struct Capture {
    bytes: Vec<u8>,
    truncated: bool,
}

/// Écrit `input` à l'enfant s'il y en a une, lit ses deux sorties jusqu'à
/// leur fin, puis attend sa sortie.
pub(super) async fn collect(
    child: &mut Child,
    limit: usize,
    line: &str,
    input: Option<&[u8]>,
) -> io::Result<Output> {
    let stdin = child.stdin.take();
    let stdout = child.stdout.take();
    let stderr = child.stderr.take();
    let ((), stdout, stderr) = tokio::try_join!(
        feed(stdin, input),
        read_bounded(stdout, limit),
        read_bounded(stderr, limit)
    )?;
    for (name, capture) in [("stdout", &stdout), ("stderr", &stderr)] {
        if capture.truncated {
            tracing::warn!(command = %line, stream = name, limit, "sortie tronquée");
        }
    }
    let status = child.wait().await?;
    Ok(Output {
        status,
        stdout: stdout.bytes,
        stderr: stderr.bytes,
    })
}

/// Écrit `input` sur `stdin`, puis le ferme en le laissant tomber : c'est
/// la fin du flux qui dit à l'enfant qu'il a tout reçu.
///
/// Un enfant qui sort sans tout lire rompt le tuyau, et ce n'est pas cet
/// échec-là qui remonte : son code de sortie et son stderr disent pourquoi
/// il s'est arrêté, un tuyau rompu ne dit que qu'il l'a fait.
async fn feed(stdin: Option<ChildStdin>, input: Option<&[u8]>) -> io::Result<()> {
    let (Some(mut stdin), Some(input)) = (stdin, input) else {
        return Ok(());
    };
    match stdin.write_all(input).await {
        Err(error) if error.kind() == io::ErrorKind::BrokenPipe => Ok(()),
        written => written,
    }
}

// Lit jusqu'à la fin du flux quoi qu'il arrive : s'arrêter à la limite
// laisserait l'enfant bloqué sur un tuyau plein, jusqu'au délai.
async fn read_bounded<R: AsyncRead + Unpin>(
    reader: Option<R>,
    limit: usize,
) -> io::Result<Capture> {
    let Some(mut reader) = reader else {
        return Ok(Capture {
            bytes: Vec::new(),
            truncated: false,
        });
    };
    let mut capture = Capture {
        bytes: Vec::new(),
        truncated: false,
    };
    // Sur le tas : un tampon de pile grossirait chaque futur qui attend `run`.
    let mut chunk = vec![0u8; 8192];
    loop {
        let read = reader.read(&mut chunk).await?;
        if read == 0 {
            return Ok(capture);
        }
        let room = limit.saturating_sub(capture.bytes.len());
        capture.bytes.extend_from_slice(&chunk[..read.min(room)]);
        capture.truncated |= read > room;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[tokio::test]
    async fn capture_keeps_the_head_up_to_the_limit_and_drains_the_rest() -> io::Result<()> {
        let data = vec![7u8; 20_000];
        let short = read_bounded(Some(&data[..]), 10).await?;
        assert_eq!(short.bytes.len(), 10);
        assert!(short.truncated);
        let whole = read_bounded(Some(&data[..]), 30_000).await?;
        assert_eq!(whole.bytes, data);
        assert!(!whole.truncated);
        Ok(())
    }
}
