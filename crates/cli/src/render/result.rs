//! Ce qu'un rendu fini laisse, sur stdout : le fichier écrit, la durée
//! rendue, le temps qu'il a fallu.
//!
//! La forme de `probe` (SV-170), à qui la CLI doit déjà ses deux sorties :
//! un libellé et sa donnée par ligne pour l'humain, une ligne JSON sous
//! `--json`, où les temps prennent la forme du domaine — le rationnel
//! `"5/1"` d'un [`Timecode`](svarog_timeline::Timecode) — comme l'index
//! d'un projet les écrit.
//!
//! **Le chemin sort tel qu'il a été donné.** Le serveur MCP n'en publie
//! que le nom de fichier (SV-152), parce que l'agent ne partage pas
//! forcément le disque du serveur ; ici l'appelant vient d'écrire ce
//! chemin sur sa ligne de commande.
//!
//! Le temps écoulé s'écrit en millièmes : c'est ce qui se compare au
//! budget de rendu (docs/INGENIERIE.md § 4.2), et une seconde entière n'en
//! dirait pas assez.

use std::io::{self, Write};
use std::path::Path;

use serde::Serialize;
use serde_json::Value;
use svarog_render::RenderResult;

use crate::error::Error;
use crate::report::{COLUMN, Format};

/// Écrit l'issue de `done` sur stdout.
///
/// # Errors
///
/// [`Error::Output`] si stdout ne prend plus ce qui s'écrit, ou si le
/// chemin ne s'écrit pas en JSON.
pub(super) fn write(format: Format, done: &RenderResult) -> Result<(), Error> {
    let mut stdout = io::stdout().lock();
    let written = match format {
        Format::Text => write_rows(&mut stdout, done),
        Format::Json => write_line(&mut stdout, done),
    };
    written.map_err(|source| Error::Output { source })
}

// Libellé puis donnée, une ligne chacun, dans l'ordre où on les lit : le
// fichier, ce qu'il dure, ce qu'il a coûté.
fn write_rows(out: &mut impl Write, done: &RenderResult) -> io::Result<()> {
    row(out, "fichier", &done.path.display().to_string())?;
    row(out, "durée", &done.duration.to_string())?;
    row(out, "temps", &elapsed(done))
}

fn row(out: &mut impl Write, label: &str, cell: &str) -> io::Result<()> {
    writeln!(out, "{label:<COLUMN$}{cell}")
}

/// La ligne de `--json` : le chemin tel qu'il a été donné, la durée telle
/// que le domaine l'écrit, le temps écoulé en millièmes.
///
/// La durée passe par une [`Value`] plutôt que par son type : celui-ci
/// vit dans `timeline`, dont la CLI n'a rien d'autre à nommer.
#[derive(Serialize)]
struct Line<'a> {
    path: &'a Path,
    duration: Value,
    elapsed_ms: u64,
}

fn write_line(out: &mut impl Write, done: &RenderResult) -> io::Result<()> {
    // Saturer plutôt que refuser : `as_millis` rend un `u128`, et une
    // durée au-delà de ce qu'un `u64` porte n'est pas un rendu.
    let elapsed_ms = u64::try_from(done.elapsed.as_millis()).unwrap_or(u64::MAX);
    let line = serde_json::to_string(&Line {
        path: &done.path,
        duration: serde_json::to_value(done.duration)?,
        elapsed_ms,
    })?;
    writeln!(out, "{line}")
}

/// Le temps écoulé en secondes et millièmes : `4.310 s`.
fn elapsed(done: &RenderResult) -> String {
    format!(
        "{}.{:03} s",
        done.elapsed.as_secs(),
        done.elapsed.subsec_millis()
    )
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::path::PathBuf;
    use std::time::Duration;

    use svarog_timeline::Timecode;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Cinq secondes rendues en quatre secondes et trois cent dix
    /// millièmes.
    fn done() -> Result<RenderResult, Box<dyn StdError>> {
        Ok(RenderResult {
            path: PathBuf::from("out/final.mp4"),
            duration: Timecode::new(5, 1)?,
            elapsed: Duration::from_millis(4_310),
        })
    }

    #[test]
    fn the_table_names_the_file_its_duration_and_what_it_took() -> TestResult {
        let mut out = Vec::new();
        write_rows(&mut out, &done()?)?;
        let expected = [
            "fichier      out/final.mp4",
            "durée        00:00:05.000",
            "temps        4.310 s",
            "",
        ]
        .join("\n");
        assert_eq!(String::from_utf8(out)?, expected);
        Ok(())
    }

    #[test]
    fn the_json_line_carries_the_path_and_the_times_as_the_domain_writes_them() -> TestResult {
        let mut out = Vec::new();
        write_line(&mut out, &done()?)?;
        let written = String::from_utf8(out)?;
        assert_eq!(written.lines().count(), 1, "{written}");
        let parsed: serde_json::Value = serde_json::from_str(&written)?;
        assert_eq!(parsed["path"], "out/final.mp4");
        assert_eq!(parsed["duration"], "5/1");
        assert_eq!(parsed["elapsed_ms"], 4_310);
        Ok(())
    }

    #[test]
    fn an_elapsed_time_keeps_its_thousandths() -> TestResult {
        let mut quick = done()?;
        quick.elapsed = Duration::from_millis(7);
        assert_eq!(elapsed(&quick), "0.007 s");
        quick.elapsed = Duration::from_secs(90);
        assert_eq!(elapsed(&quick), "90.000 s");
        Ok(())
    }
}
