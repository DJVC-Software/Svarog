//! Comment une erreur atteint stderr : `error: message` pour l'humain, une
//! ligne `{"error":{"code":n,"message":"…"}}` sous `--json`. Le code de
//! sortie est celui de [`Error::exit`], quelle que soit la forme. C'est la
//! frontière de `docs/INGENIERIE.md` § 2.4 : l'erreur y est journalisée une
//! fois, puis convertie en code.

use std::io::{self, Write};
use std::process::ExitCode;

use serde_json::json;

use crate::error::Error;
use crate::exit::Exit;

/// Largeur de la colonne des libellés, dans toute sortie en tableau.
///
/// La CLI n'a qu'une mise en page, et une largeur tenue par copie diverge
/// à la première retouche : `probe` (SV-170) l'a fixée, `render` (SV-172)
/// la lit. Chaque commande garde son `row`, dont les formes diffèrent.
pub(crate) const COLUMN: usize = 13;

/// Forme de ce que `svarog` écrit, choisie par `--json`.
///
/// Sous [`Format::Json`], stdout ne porte que des objets JSON, un par ligne,
/// et stderr des erreurs de la même forme ; seules l'aide et la version
/// (`--help`, `--version`) restent le texte de clap, elles s'adressent à
/// l'humain.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Format {
    /// Texte pour l'humain.
    Text,
    /// Un objet JSON par ligne, pour un script.
    Json,
}

/// Où va le journal, pour que l'erreur ne soit dite qu'une fois sur stderr.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Journal {
    /// stderr : la ligne de rapport est l'entrée du journal.
    Stderr,
    /// Un fichier (`--log-file`) : le rapport va sur stderr, l'entrée dans le fichier.
    File,
}

/// Journalise l'erreur, l'écrit sur stderr dans la forme demandée et rend
/// son code.
#[must_use]
pub fn report(format: Format, journal: Journal, error: &Error) -> ExitCode {
    announce(format, journal, error).into()
}

/// Comme [`report`], le code encore comparable : une commande qui sonde
/// plusieurs fichiers rapporte chaque échec et rend le pire code.
#[must_use]
pub(crate) fn announce(format: Format, journal: Journal, error: &Error) -> Exit {
    let exit = error.exit();
    // Une seule fois, ici : le refus de clap, le journal qui ne se pose pas
    // et la commande qui échoue passent tous par cette fonction. Quand le
    // journal est stderr, la ligne de rapport est cette unique entrée ; la
    // doubler d'un événement `tracing` dirait la même chose deux fois.
    if journal == Journal::File {
        tracing::error!(code = exit.code(), "{error}");
    }
    // stderr fermé : rien à dire de plus, le code de sortie parle seul.
    let _ = write(format, error, exit);
    exit
}

fn write(format: Format, error: &Error, exit: Exit) -> io::Result<()> {
    match (format, error) {
        // clap met en forme ses refus lui-même : usage, couleurs, conseil `--help`.
        (Format::Text, Error::Args { source }) => source.print(),
        (Format::Text, _) => writeln!(io::stderr().lock(), "error: {error}"),
        (Format::Json, _) => writeln!(io::stderr().lock(), "{}", json_line(exit, error)),
    }
}

fn json_line(exit: Exit, error: &Error) -> String {
    json!({ "error": { "code": exit.code(), "message": error.to_string() } }).to_string()
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_json_error_is_one_line_carrying_the_code_and_the_message() -> TestResult {
        let error = Error::NotYetAvailable {
            name: "transcribe",
            ticket: "SV-171",
        };
        let line = json_line(error.exit(), &error);
        assert_eq!(line.lines().count(), 1, "{line}");
        let parsed: serde_json::Value = serde_json::from_str(&line)?;
        assert_eq!(parsed["error"]["code"], 1);
        let message = parsed["error"]["message"].as_str().unwrap_or_default();
        assert!(message.contains("transcribe"), "{message}");
        assert!(message.contains("SV-171"), "{message}");
        Ok(())
    }
}
