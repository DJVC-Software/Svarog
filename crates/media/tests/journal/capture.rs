//! Le journal capturé d'un test : ce que `tracing` a écrit pendant un
//! appel, sous le filtre du critère, relu ligne à ligne après coup.

use std::io;
use std::sync::{Arc, Mutex};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Ce que le journal a écrit, lisible après coup.
#[derive(Clone, Default)]
pub(crate) struct Journal(Arc<Mutex<Vec<u8>>>);

impl Journal {
    /// Exécute `work` sous un abonné filtré comme le critère —
    /// `svarog_media=debug` — et rend son résultat avec les lignes écrites.
    pub(crate) fn capture<T>(work: impl FnOnce() -> T) -> (T, Vec<String>) {
        let journal = Self::default();
        let subscriber = tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new("svarog_media=debug"))
            .with_ansi(false)
            .with_writer(journal.clone())
            .finish();
        let result = {
            let _guard = tracing::subscriber::set_default(subscriber);
            work()
        };
        (result, journal.lines())
    }

    fn lines(&self) -> Vec<String> {
        self.0
            .lock()
            .map(|bytes| {
                String::from_utf8_lossy(&bytes)
                    .lines()
                    .map(str::to_owned)
                    .collect()
            })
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

/// Les lignes qui contiennent `needle`.
pub(crate) fn lines_with<'a>(lines: &'a [String], needle: &str) -> Vec<&'a String> {
    lines.iter().filter(|line| line.contains(needle)).collect()
}

/// La ligne de commande derrière `command=` sur une ligne de lancement.
pub(crate) fn command_of(line: &str) -> Option<&str> {
    line.split_once("command=").map(|(_, rest)| rest.trim())
}
