//! Le journal capturé d'un test : ce que `tracing` a écrit pendant un
//! appel, relu après pour vérifier qu'une clé n'y est pas.

use std::io;
use std::sync::{Arc, Mutex};

use tracing_subscriber::fmt::MakeWriter;

/// Ce que le journal a écrit, lisible après coup.
#[derive(Clone, Default)]
pub(crate) struct Journal(Arc<Mutex<Vec<u8>>>);

impl Journal {
    /// Exécute `work` sous un abonné qui écrit tout, jusqu'à `TRACE`, et
    /// rend son résultat avec le texte du journal.
    pub(crate) fn capture<T>(work: impl FnOnce() -> T) -> (T, String) {
        let journal = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_max_level(tracing::Level::TRACE)
            .with_ansi(false)
            .with_writer(journal.clone())
            .finish();
        let result = {
            let _guard = tracing::subscriber::set_default(subscriber);
            work()
        };
        (result, journal.text())
    }

    fn text(&self) -> String {
        self.0
            .lock()
            .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
            .unwrap_or_default()
    }
}

impl io::Write for Journal {
    fn write(&mut self, buf: &[u8]) -> io::Result<usize> {
        if let Ok(mut bytes) = self.0.lock() {
            bytes.extend_from_slice(buf);
        }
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
