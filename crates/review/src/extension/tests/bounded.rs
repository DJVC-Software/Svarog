//! La sortie d'une extension, bornée par ligne.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use tokio::io::AsyncReadExt;

use crate::extension::bounded::Bounded;

/// Lit `bytes` entier sous une borne de `limit` octets par ligne ; vrai si
/// la lecture a abouti, et l'état du drapeau.
fn read(bytes: &[u8], limit: usize) -> Result<(bool, bool), std::io::Error> {
    let runtime = tokio::runtime::Builder::new_current_thread().build()?;
    let over = Arc::new(AtomicBool::new(false));
    let mut bounded = Bounded::new(bytes, limit, Arc::clone(&over));
    let mut sink = Vec::new();
    let read = runtime.block_on(bounded.read_to_end(&mut sink));
    Ok((read.is_ok(), over.load(Ordering::Acquire)))
}

/// La mutation qu'il tue : la borne comptée sur tout le flux, et une
/// extension qui parle longtemps coupée sans avoir rien dit de trop.
#[test]
fn many_lines_under_the_limit_read_through() -> std::io::Result<()> {
    let lines = "0123456789\n".repeat(100);
    assert_eq!(read(lines.as_bytes(), 10)?, (true, false));
    Ok(())
}

/// LE CRITÈRE : une réponse de plus que la borne est refusée.
#[test]
fn a_line_over_the_limit_fails_the_read_and_raises_the_flag() -> std::io::Result<()> {
    let line = format!("{}\n", "x".repeat(11));
    assert_eq!(read(line.as_bytes(), 10)?, (false, true));
    Ok(())
}
