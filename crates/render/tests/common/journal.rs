//! Le journal du crate, capturé et relu ligne à ligne, comme
//! `tests/journal/` de `media`.
//!
//! Deux poses, parce que deux tests ne journalisent pas du même endroit.
//! [`Journal::capture`] pose l'abonné du fil courant, ce qu'il faut à un
//! appel bloquant qui écrit depuis ce fil-là
//! ([`HardwareEncoders::detect`](svarog_render::HardwareEncoders::detect),
//! `tests/hardware.rs`). [`Journal::global`] le pose pour tout le
//! processus, ce qu'il faut à l'adaptateur (`tests/journal.rs`) : sa
//! tâche de suivi écrit depuis un fil de l'exécuteur, qu'un abonné de fil
//! ne toucherait pas.

use std::io;
use std::sync::{Arc, Mutex};

use tracing_subscriber::EnvFilter;
use tracing_subscriber::fmt::MakeWriter;

/// Ce que le journal a écrit, lisible après coup.
#[derive(Clone, Default)]
pub struct Journal(Arc<Mutex<Vec<u8>>>);

impl Journal {
    /// Exécute `work` sous un abonné du fil courant, filtré par `filter`,
    /// et rend son résultat avec les lignes écrites.
    pub fn capture<T>(filter: &str, work: impl FnOnce() -> T) -> (T, Vec<String>) {
        let journal = Self::default();
        let result = {
            let _guard = tracing::subscriber::set_default(journal.subscriber(filter));
            work()
        };
        (result, journal.lines())
    }

    /// Pose l'abonné de tout le processus, filtré par `filter`, et rend
    /// le journal qu'il écrit.
    ///
    /// Une seule fois par processus — `nextest` en donne un par test, et
    /// une seconde pose échouerait. Ce que le journal a reçu se relit par
    /// [`Journal::lines`], au fil du test.
    pub fn global(filter: &str) -> Result<Self, Box<dyn std::error::Error>> {
        let journal = Self::default();
        tracing::subscriber::set_global_default(journal.subscriber(filter))?;
        Ok(journal)
    }

    /// Les lignes écrites jusqu'ici.
    pub fn lines(&self) -> Vec<String> {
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

    /// Les lignes de niveau `level` qui contiennent `needle`.
    pub fn lines_with<'a>(lines: &'a [String], level: &str, needle: &str) -> Vec<&'a String> {
        lines
            .iter()
            .filter(|line| line.contains(level) && line.contains(needle))
            .collect()
    }

    /// La seule ligne de niveau `level` qui contient `needle`.
    pub fn line_with<'a>(
        lines: &'a [String],
        level: &str,
        needle: &str,
    ) -> Result<&'a String, Box<dyn std::error::Error>> {
        match Self::lines_with(lines, level, needle)[..] {
            [line] => Ok(line),
            _ => {
                Err(format!("une seule ligne {level} « {needle} » attendue dans {lines:#?}").into())
            }
        }
    }

    fn subscriber(&self, filter: &str) -> impl tracing::Subscriber + Send + Sync + use<> {
        tracing_subscriber::fmt()
            .with_env_filter(EnvFilter::new(filter))
            .with_ansi(false)
            .with_writer(self.clone())
            .finish()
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
