//! Ce qui se décide sans processus : la ligne de commande de ffmpeg. Du
//! code pur, fixé par des tests à la lettre près — un argument qui bouge
//! change ce que ffmpeg produit. Le nom de l'extrait est celui du cache
//! (`cache/key.rs`).

use std::ffi::OsString;
use std::path::Path;

use crate::domain::{AudioFormat, AudioSpec};

/// `-v error -y -i <input> -map 0:a:0 -ac <canaux> -ar <fréquence> <codec>
/// <output>` : le premier flux audio du conteneur, rééchantillonné et
/// remixé dans la forme demandée.
pub(super) fn arguments(input: &Path, spec: AudioSpec, output: &Path) -> Vec<OsString> {
    let channels = spec.channels.to_string();
    let sample_rate = spec.sample_rate.to_string();
    let mut args: Vec<OsString> = Vec::with_capacity(16);
    args.extend(["-v", "error", "-y", "-i"].map(OsString::from));
    args.push(input.into());
    args.extend(["-map", "0:a:0", "-ac", &channels, "-ar", &sample_rate].map(OsString::from));
    args.extend(codec_arguments(spec.format).iter().map(OsString::from));
    args.push(output.into());
    args
}

/// Le codec, et sa profondeur là où l'encodeur ne la fixe pas lui-même :
/// `pcm_s16le` dit 16 bits, `flac` prend ce qu'on lui donne.
const fn codec_arguments(format: AudioFormat) -> &'static [&'static str] {
    match format {
        AudioFormat::Wav => &["-c:a", "pcm_s16le"],
        AudioFormat::Flac => &["-c:a", "flac", "-sample_fmt", "s16"],
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::{NonZeroU8, NonZeroU32};
    use std::time::Duration;

    use svarog_platform::process::Command;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn spec(sample_rate: u32, channels: u8, format: AudioFormat) -> Result<AudioSpec, String> {
        Ok(AudioSpec {
            sample_rate: NonZeroU32::new(sample_rate).ok_or("fréquence nulle")?,
            channels: NonZeroU8::new(channels).ok_or("canal nul")?,
            format,
        })
    }

    /// La ligne rejouable, telle que le journal l'écrit.
    fn command_line(spec: AudioSpec, output: &str) -> String {
        Command::new(
            "ffmpeg",
            arguments(Path::new("in.mp4"), spec, Path::new(output)),
            Duration::from_secs(1),
        )
        .to_string()
    }

    #[test]
    fn the_command_line_maps_the_first_audio_stream_and_names_the_codec() -> TestResult {
        assert_eq!(
            command_line(spec(16_000, 1, AudioFormat::Wav)?, "out.wav"),
            "ffmpeg -v error -y -i in.mp4 -map 0:a:0 -ac 1 -ar 16000 -c:a pcm_s16le out.wav"
        );
        assert_eq!(
            command_line(spec(48_000, 2, AudioFormat::Flac)?, "out.flac"),
            "ffmpeg -v error -y -i in.mp4 -map 0:a:0 -ac 2 -ar 48000 -c:a flac -sample_fmt s16 out.flac"
        );
        Ok(())
    }
}
