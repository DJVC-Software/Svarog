//! `svarog probe <fichier>...` : ce que Svarog voit de chaque média (SV-170).
//!
//! Chaque fichier est sondé par [`FfprobeProber`] sur le `ffprobe` que
//! `media` a trouvé — une détection pour toute la commande. Un fichier qui
//! ne se sonde pas n'arrête pas les suivants : son échec part sur stderr
//! aussitôt, dans la forme que `--json` choisit, et la commande rend le pire
//! code rencontré — 2 pour un fichier absent, tronqué ou que le moteur ne
//! joue pas, 3 si une sonde dépasse son délai. Un script lit ainsi tout ce
//! qui se sonde en une passe et sait, par le code, qu'il manque quelque
//! chose.
//!
//! Un fichier sondé s'écrit sur stdout, dans l'ordre demandé : un tableau
//! pour l'humain — libellés et données, un flux par ligne —, ou une ligne
//! `{"path":…,"info":…}` où `info` est la [`MediaInfo`] telle que `media` la
//! sérialise, la forme de l'index d'un projet : le chemin à côté, jamais
//! dedans, une description relue reste une `MediaInfo`.

use std::io::{self, Write};
use std::path::{Path, PathBuf};
use std::time::Duration;

use serde::Serialize;
use svarog_media::{FfprobeProber, MediaInfo, Prober, Stream};
use svarog_platform::config::Config;

use crate::error::Error;
use crate::exit::Exit;
use crate::ffmpeg;
// « sous-titres » et une fréquence `192000 Hz` tiennent dans `COLUMN`
// avec leur marge : c'est cette commande qui a fixé la largeur.
use crate::report::{COLUMN, Format, Journal, announce};

/// Au-delà, ffprobe est tué et le fichier rapporté en délai dépassé. Lire
/// les en-têtes d'un conteneur sain prend des millisecondes ; trente
/// secondes absorbent un disque réseau lent, jamais un décodage.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Sonde `files` l'un après l'autre et écrit chaque description sur stdout.
///
/// Rend le pire [`Exit`] rencontré, [`Exit::Success`] si tout s'est sondé.
///
/// # Errors
///
/// [`Error::Binaries`] ou [`Error::Runtime`] si ffmpeg ne se trouve pas ou
/// ne convient pas ; [`Error::Output`] si stdout ne s'écrit plus. Un fichier
/// qui ne se sonde pas n'est pas une erreur de la commande : il est
/// rapporté, et le suivant est sondé.
pub(crate) fn run(
    files: &[PathBuf],
    config: &Config,
    format: Format,
    journal: Journal,
) -> Result<Exit, Error> {
    let binaries = ffmpeg::binaries(config)?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), PROBE_TIMEOUT);
    let mut exit = Exit::Success;
    for path in files {
        match prober.probe(path) {
            Ok(info) => write(format, path, &info)?,
            Err(source) => {
                let failed = announce(format, journal, &Error::from(source));
                exit = worst(exit, failed);
            }
        }
    }
    Ok(exit)
}

// Par la table des codes : 3 (exécution) prime sur 2 (entrée), qui prime
// sur 0.
fn worst(so_far: Exit, failed: Exit) -> Exit {
    if failed.code() > so_far.code() {
        failed
    } else {
        so_far
    }
}

fn write(format: Format, path: &Path, info: &MediaInfo) -> Result<(), Error> {
    let mut stdout = io::stdout().lock();
    let written = match format {
        Format::Text => write_table(&mut stdout, path, info),
        Format::Json => write_line(&mut stdout, path, info),
    };
    written.map_err(|source| Error::Output { source })
}

/// La ligne de `--json` : le chemin tel que tapé, la description telle
/// que `media` l'écrit.
#[derive(Serialize)]
struct Line<'a> {
    path: &'a Path,
    info: &'a MediaInfo,
}

fn write_line(out: &mut impl Write, path: &Path, info: &MediaInfo) -> io::Result<()> {
    let line = serde_json::to_string(&Line { path, info })?;
    writeln!(out, "{line}")
}

// Libellé puis donnée, un flux par ligne dans l'ordre du conteneur, une
// ligne vide pour séparer du fichier suivant.
fn write_table(out: &mut impl Write, path: &Path, info: &MediaInfo) -> io::Result<()> {
    row(out, &["fichier".to_owned(), path.display().to_string()])?;
    row(out, &["conteneur".to_owned(), info.container.clone()])?;
    row(out, &["durée".to_owned(), info.duration.to_string()])?;
    for stream in &info.streams {
        row(out, &cells(stream))?;
    }
    writeln!(out)
}

// Chaque cellule sauf la dernière est complétée à `COLUMN` : pas d'espace
// en fin de ligne.
fn row(out: &mut impl Write, cells: &[String]) -> io::Result<()> {
    let Some((last, head)) = cells.split_last() else {
        return writeln!(out);
    };
    for cell in head {
        write!(out, "{cell:<COLUMN$}")?;
    }
    writeln!(out, "{last}")
}

// Ce que le ticket demande de chaque flux, rien de plus ; une langue
// absente n'occupe pas de cellule.
fn cells(stream: &Stream) -> Vec<String> {
    match stream {
        Stream::Video {
            codec,
            width,
            height,
            frame_rate,
            ..
        } => vec![
            "vidéo".to_owned(),
            codec.clone(),
            format!("{width}x{height}"),
            format!(
                "{} i/s",
                frame_rate_cell(frame_rate.num().get(), frame_rate.den().get())
            ),
        ],
        Stream::Audio {
            codec,
            sample_rate,
            channels,
            language,
            ..
        } => {
            let unit = if *channels == 1 { "canal" } else { "canaux" };
            let mut cells = vec![
                "audio".to_owned(),
                codec.clone(),
                format!("{channels} {unit}"),
                format!("{sample_rate} Hz"),
            ];
            cells.extend(language.clone());
            cells
        }
        Stream::Subtitle { codec, language } => {
            let mut cells = vec!["sous-titres".to_owned(), codec.clone()];
            cells.extend(language.clone());
            cells
        }
    }
}

// La fraction du domaine (`30000/1001`), jamais un arrondi ; entière, elle
// s'écrit sans son dénominateur.
fn frame_rate_cell(num: u32, den: u32) -> String {
    if den == 1 {
        num.to_string()
    } else {
        format!("{num}/{den}")
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Une description écrite par `media` : deux flux audio étiquetés, une
    // cadence NTSC pour voir la fraction.
    fn described() -> Result<MediaInfo, serde_json::Error> {
        serde_json::from_str(concat!(
            r#"{"container":"mov,mp4","duration":"5/1","streams":["#,
            r#"{"Video":{"codec":"h264","width":1280,"height":720,"frame_rate":"30000/1001","#,
            r#""pixel_format":"yuv420p","color":null}},"#,
            r#"{"Audio":{"codec":"aac","sample_rate":48000,"channels":1,"layout":"mono","#,
            r#""language":"fra"}},"#,
            r#"{"Audio":{"codec":"aac","sample_rate":48000,"channels":2,"layout":"stereo","#,
            r#""language":null}},"#,
            r#"{"Subtitle":{"codec":"subrip","language":"srp"}}]}"#
        ))
    }

    #[test]
    fn the_table_lists_the_file_then_one_labelled_row_per_stream() -> TestResult {
        let mut out = Vec::new();
        write_table(&mut out, Path::new("clip.mp4"), &described()?)?;
        let expected = [
            "fichier      clip.mp4",
            "conteneur    mov,mp4",
            "durée        00:00:05.000",
            "vidéo        h264         1280x720     30000/1001 i/s",
            "audio        aac          1 canal      48000 Hz     fra",
            "audio        aac          2 canaux     48000 Hz",
            "sous-titres  subrip       srp",
            "",
        ]
        .join("\n")
            + "\n";
        assert_eq!(String::from_utf8(out)?, expected);
        Ok(())
    }

    #[test]
    fn an_integral_frame_rate_is_written_without_its_denominator() -> TestResult {
        let info: MediaInfo = serde_json::from_str(concat!(
            r#"{"container":"matroska","duration":"1/1","streams":["#,
            r#"{"Video":{"codec":"vp9","width":640,"height":360,"frame_rate":"25/1","#,
            r#""pixel_format":"yuv420p","color":null}}]}"#
        ))?;
        assert_eq!(
            cells(&info.streams[0]),
            ["vidéo", "vp9", "640x360", "25 i/s"]
        );
        Ok(())
    }

    #[test]
    fn the_json_line_carries_the_path_beside_an_intact_media_info() -> TestResult {
        let info = described()?;
        let mut out = Vec::new();
        write_line(&mut out, Path::new("clip.mp4"), &info)?;
        let text = String::from_utf8(out)?;
        assert_eq!(text.lines().count(), 1, "{text}");
        let parsed: serde_json::Value = serde_json::from_str(&text)?;
        assert_eq!(parsed["path"], "clip.mp4");
        assert_eq!(
            serde_json::from_value::<MediaInfo>(parsed["info"].clone())?,
            info
        );
        Ok(())
    }

    #[test]
    fn the_worst_code_wins_and_success_never_hides_a_failure() {
        assert_eq!(worst(Exit::Success, Exit::Input), Exit::Input);
        assert_eq!(worst(Exit::Input, Exit::Success), Exit::Input);
        assert_eq!(worst(Exit::Input, Exit::Execution), Exit::Execution);
        assert_eq!(worst(Exit::Execution, Exit::Input), Exit::Execution);
    }
}
