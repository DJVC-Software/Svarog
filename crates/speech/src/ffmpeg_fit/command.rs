//! Ce qui se décide sans processus : le nom du fichier ajusté et la ligne
//! de commande de ffmpeg. Du code pur, fixé par des tests à la lettre près
//! — un argument qui bouge change ce que ffmpeg produit.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use svarog_timeline::{Ratio, Timecode};

use super::plan::StretchFilter;

/// Suffixe du fichier ajusté, à côté de la synthèse.
const SUFFIX: &str = "-fit.wav";

/// `<synthèse sans extension>-fit.wav` : `out/0001.wav` et `out/0001.mp3`
/// donnent tous deux `out/0001-fit.wav`.
pub(super) fn output_path(input: &Path) -> PathBuf {
    let mut output = input.with_extension("").into_os_string();
    output.push(SUFFIX);
    PathBuf::from(output)
}

/// La chaîne de filtres : le filtre qui accélère, s'il y en a un, puis
/// `apad`, du silence sans fin que `-t` coupe au segment.
///
/// La vitesse est écrite en fraction, `atempo=11/10` : ffmpeg évalue ses
/// options numériques comme des expressions, et la ligne journalisée garde
/// le rapport exact au lieu d'un décimal arrondi.
pub(super) fn filter_chain(stretch: Option<StretchFilter>, by: Ratio) -> String {
    let (num, den) = (by.num(), by.den());
    match stretch {
        None => "apad".to_owned(),
        Some(StretchFilter::Atempo) => format!("atempo={num}/{den},apad"),
        Some(StretchFilter::Rubberband) => format!("rubberband=tempo={num}/{den},apad"),
    }
}

/// `-v error -y -i <input> -map 0:a:0 -af <filters> -t <durée> -c:a
/// pcm_s16le <output>` : le premier flux audio — un MP3 peut porter une
/// pochette —, filtré, coupé à la durée du segment, en PCM 16 bits à la
/// fréquence et aux canaux de l'entrée.
pub(super) fn arguments(
    input: &Path,
    filters: &str,
    target: Timecode,
    output: &Path,
) -> Vec<OsString> {
    let duration = seconds(target);
    let mut args: Vec<OsString> = Vec::with_capacity(16);
    args.extend(["-v", "error", "-y", "-i"].map(OsString::from));
    args.push(input.into());
    args.extend(["-map", "0:a:0", "-af", filters, "-t", &duration].map(OsString::from));
    args.extend(["-c:a", "pcm_s16le"].map(OsString::from));
    args.push(output.into());
    args
}

/// `S.uuuuuu` : la durée en secondes, six décimales, tronquée — la
/// précision à laquelle ffmpeg lit `-t`.
fn seconds(t: Timecode) -> String {
    let micros = i128::from(t.num()) * 1_000_000 / i128::from(t.den().get());
    format!("{}.{:06}", micros / 1_000_000, micros % 1_000_000)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::time::Duration;

    use svarog_platform::process::Command;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// La ligne rejouable, telle que le journal l'écrit.
    fn command_line(filters: &str, target: Timecode) -> String {
        Command::new(
            "ffmpeg",
            arguments(
                Path::new("in.wav"),
                filters,
                target,
                Path::new("in-fit.wav"),
            ),
            Duration::from_secs(1),
        )
        .to_string()
    }

    #[test]
    fn the_output_sits_next_to_the_input_with_the_suffix_whatever_the_extension() {
        assert_eq!(
            output_path(Path::new("out/0001.wav")),
            Path::new("out/0001-fit.wav")
        );
        assert_eq!(
            output_path(Path::new("out/0001.mp3")),
            Path::new("out/0001-fit.wav")
        );
        assert_eq!(
            output_path(Path::new("out/v.2.flac")),
            Path::new("out/v.2-fit.wav")
        );
    }

    #[test]
    fn the_filter_chain_names_the_filter_the_fraction_and_the_padding() -> TestResult {
        assert_eq!(filter_chain(None, Ratio::default()), "apad");
        assert_eq!(
            filter_chain(Some(StretchFilter::Atempo), Ratio::new(11, 10)?),
            "atempo=11/10,apad"
        );
        assert_eq!(
            filter_chain(Some(StretchFilter::Rubberband), Ratio::new(6, 5)?),
            "rubberband=tempo=6/5,apad"
        );
        Ok(())
    }

    #[test]
    fn the_command_line_maps_the_first_audio_stream_filters_and_cuts() -> TestResult {
        assert_eq!(
            command_line("atempo=11/10,apad", Timecode::new(2, 1)?),
            "ffmpeg -v error -y -i in.wav -map 0:a:0 -af atempo=11/10,apad -t 2.000000 \
             -c:a pcm_s16le in-fit.wav"
        );
        Ok(())
    }

    #[test]
    fn the_duration_is_written_in_seconds_with_six_decimals() -> TestResult {
        assert_eq!(seconds(Timecode::new(2, 1)?), "2.000000");
        assert_eq!(seconds(Timecode::new(126, 25)?), "5.040000");
        assert_eq!(seconds(Timecode::new(1, 3)?), "0.333333");
        assert_eq!(seconds(Timecode::new(3_661, 1)?), "3661.000000");
        Ok(())
    }
}
