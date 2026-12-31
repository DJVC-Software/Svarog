//! Le journal du crate, capturé et relu ligne à ligne, sur le modèle de
//! `render/tests/common/journal.rs`.
//!
//! **L'abonné est celui du fil courant, et c'est ce qui borne son usage.**
//! `#[tokio::test]` tourne sur un exécuteur `current_thread` : la tâche où
//! `rmcp` sert une requête tourne sur le fil du test, et l'abonné la voit.
//! Sous un exécuteur `multi_thread`, elle tournerait sur un fil ouvrier
//! qu'il ne voit pas. Un abonné global verrait tout, mais il ne se pose
//! qu'une fois par processus, et sous `cargo test`, où les tests sont des
//! fils d'un même processus, il recueillerait les lignes des voisins.

use std::io;
use std::sync::{Arc, Mutex, PoisonError};

use tracing::subscriber::DefaultGuard;
use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Ce que le journal a écrit, lisible après coup.
#[derive(Clone, Default)]
pub(crate) struct Journal(Arc<Mutex<Vec<u8>>>);

impl Journal {
    /// Un journal filtré par `filter`, abonné du fil courant tant que la
    /// garde rendue vit.
    ///
    /// La garde se nomme : liée à `_`, elle mourrait aussitôt, et le
    /// journal resterait vide sans que rien ne le dise.
    pub(crate) fn on_this_thread(filter: &str) -> (Self, DefaultGuard) {
        let journal = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new(filter))
            .with_ansi(false)
            .with_writer(journal.clone())
            .finish();
        let guard = tracing::subscriber::set_default(subscriber);
        (journal, guard)
    }

    /// Les lignes écrites jusqu'ici.
    pub(crate) fn lines(&self) -> Vec<String> {
        let bytes = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        String::from_utf8_lossy(&bytes)
            .lines()
            .map(str::to_owned)
            .collect()
    }
}

impl io::Write for Journal {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend_from_slice(buf);
        Ok(buf.len())
    }

    fn flush(&mut self) -> io::Result<()> {
        Ok(())
    }
}

impl<'a> MakeWriter<'a> for Journal {
    type Writer = Self;

    fn make_writer(&'a self) -> Self::Writer {
        self.clone()
    }
}
