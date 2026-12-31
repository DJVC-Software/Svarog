//! La sortie d'une extension, bornée par message (ADR 0019) : un message
//! MCP sur stdio est une ligne, et une ligne de plus de 1 Mio est refusée.
//!
//! **Refuser, c'est fermer.** Le transport de `rmcp` sait jeter une ligne
//! trop longue et continuer (`with_max_line_length`), mais la requête dont
//! elle était la réponse resterait alors en vol jusqu'au délai de dix
//! minutes, sans rien dire. Ici, la lecture échoue dès que la ligne passe
//! la borne : le transport tombe, l'appel en vol avec lui, et le drapeau
//! dit à la tâche de l'extension pourquoi. Rien au-delà de la borne n'est
//! gardé en mémoire.

use std::io;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::task::{Context, Poll};

use tokio::io::{AsyncRead, ReadBuf};

/// Une lecture dont aucune ligne ne dépasse `limit` octets.
pub(crate) struct Bounded<R> {
    inner: R,
    limit: usize,
    /// Les octets de la ligne en cours, depuis le dernier saut de ligne.
    line: usize,
    /// Levé quand une ligne a passé la borne.
    over: Arc<AtomicBool>,
}

impl<R> Bounded<R> {
    /// `inner`, borné à `limit` octets par ligne ; `over` se lève au
    /// premier dépassement.
    pub(crate) const fn new(inner: R, limit: usize, over: Arc<AtomicBool>) -> Self {
        Self {
            inner,
            limit,
            line: 0,
            over,
        }
    }
}

/// Compte `read`, les octets que la dernière lecture a rendus, dans
/// `line` ; faux si une ligne y passe `limit`.
fn count(line: &mut usize, limit: usize, read: &[u8]) -> bool {
    for byte in read {
        if *byte == b'\n' {
            *line = 0;
        } else {
            *line += 1;
            if *line > limit {
                return false;
            }
        }
    }
    true
}

impl<R: AsyncRead + Unpin> AsyncRead for Bounded<R> {
    fn poll_read(
        mut self: Pin<&mut Self>,
        cx: &mut Context<'_>,
        buf: &mut ReadBuf<'_>,
    ) -> Poll<io::Result<()>> {
        let this = &mut *self;
        let before = buf.filled().len();
        let polled = Pin::new(&mut this.inner).poll_read(cx, buf);
        if let Poll::Ready(Ok(())) = &polled {
            let fresh = buf.filled().get(before..).unwrap_or_default();
            if !count(&mut this.line, this.limit, fresh) {
                this.over.store(true, Ordering::Release);
                // Une lecture qui échoue ne rend aucun octet : tokio le
                // vérifie.
                buf.set_filled(before);
                return Poll::Ready(Err(io::Error::other("message de plus de 1 Mio")));
            }
        }
        polled
    }
}
