//! Le décodage d'un son à ranger (SV-489), par un processus ffmpeg lancé
//! avec un tableau d'arguments : `-v error -t 121 -i <son> -map 0:a:0 -af
//! aformat=sample_fmts=flt:channel_layouts=mono|stereo -ar 48000 -c:a
//! pcm_f32le -f wav pipe:1`.
//!
//! **Du WAV sur stdout, pas des flottants nus** : son en-tête dit le nombre
//! de canaux, qu'un `f32le` tairait. `aformat` garde un son mono en mono,
//! un stéréo en stéréo, et mixe en stéréo ce qui a plus de canaux. Le pipe
//! ne se rembobine pas : ffmpeg n'y récrit pas la taille des données, et
//! tout ce qui suit l'en-tête `data` est lu comme échantillons.
//!
//! **Deux minutes au plus** : un bruitage dure des secondes. ffmpeg lit une
//! seconde de plus, ce qui distingue un son de deux minutes pile d'un son
//! plus long, refusé ; la capture de stdout est bornée d'autant.

use std::ffi::OsString;
use std::path::Path;
use std::time::Duration;

use svarog_platform::process::Command;

use super::dsp::RATE;
use crate::domain::Error;
use crate::launch;

/// La plus longue durée d'un son rangé, en secondes.
pub(super) const MAX_SECONDS: usize = 120;

/// Des échantillons flottants, canaux entrelacés, à 48 kHz.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Decoded {
    pub(super) samples: Vec<f32>,
    pub(super) channels: usize,
}

/// Les échantillons de `input`, décodés par `ffmpeg` dans `timeout` ; la
/// raison du refus, dite à l'utilisateur, sinon.
pub(super) fn decoded(ffmpeg: &Path, input: &Path, timeout: Duration) -> Result<Decoded, String> {
    let mut command = Command::new(ffmpeg, arguments(input), timeout);
    // Quatre octets par échantillon, deux canaux au plus, et de quoi loger
    // l'en-tête.
    command.capture_limit = (MAX_SECONDS + 1) * RATE as usize * 2 * 4 + 4_096;
    let output = launch::check_exists(input)
        .and_then(|()| launch::block_on(input, launch::run(&command, input)))
        .map_err(|error| reason(&error))?;
    let decoded = parsed(&output.stdout).ok_or("ffmpeg n'a rendu aucun son lisible")?;
    if decoded.samples.len() > MAX_SECONDS * RATE as usize * decoded.channels {
        return Err(format!(
            "plus de {MAX_SECONDS} s : trop long pour un bruitage"
        ));
    }
    Ok(decoded)
}

/// La ligne de commande de [`decoded`].
fn arguments(input: &Path) -> Vec<OsString> {
    let limit = (MAX_SECONDS + 1).to_string();
    let mut args: Vec<OsString> = ["-v", "error", "-t", &limit, "-i"]
        .map(OsString::from)
        .into();
    args.push(input.into());
    let rate = RATE.to_string();
    args.extend(
        [
            "-map",
            "0:a:0",
            "-af",
            "aformat=sample_fmts=flt:channel_layouts=mono|stereo",
            "-ar",
            &rate,
            "-c:a",
            "pcm_f32le",
            "-f",
            "wav",
            "pipe:1",
        ]
        .map(OsString::from),
    );
    args
}

/// Ce que l'utilisateur lit d'un échec : sa cause, sans le chemin, que la
/// réponse nomme déjà par le nom du fichier.
fn reason(error: &Error) -> String {
    match error {
        Error::Timeout { .. } => "illisible : délai dépassé".to_owned(),
        Error::NotFound { .. } => "introuvable".to_owned(),
        Error::Unreadable { source, .. } => format!("illisible : {source}"),
        other => other.to_string(),
    }
}

/// Les échantillons d'un WAV flottant 32 bits, mono ou stéréo, tel que
/// ffmpeg l'écrit sur un pipe ; `None` pour toute autre forme.
fn parsed(bytes: &[u8]) -> Option<Decoded> {
    if bytes.get(..4)? != b"RIFF" || bytes.get(8..12)? != b"WAVE" {
        return None;
    }
    let mut at = 12;
    let mut channels = None;
    loop {
        let id = bytes.get(at..at + 4)?;
        let size = u32::from_le_bytes(bytes.get(at + 4..at + 8)?.try_into().ok()?);
        let body = at + 8;
        if id == b"fmt " {
            let count = u16::from_le_bytes(bytes.get(body + 2..body + 4)?.try_into().ok()?);
            let bits = u16::from_le_bytes(bytes.get(body + 14..body + 16)?.try_into().ok()?);
            channels = (bits == 32 && (1..=2).contains(&count)).then_some(usize::from(count));
        } else if id == b"data" {
            let (whole, _short_tail) = bytes.get(body..)?.as_chunks::<4>();
            let samples = whole.iter().map(|four| f32::from_le_bytes(*four)).collect();
            return Some(Decoded {
                samples,
                channels: channels?,
            });
        }
        // Un bloc de taille impaire est suivi d'un octet de bourrage.
        let size = usize::try_from(size).ok()?;
        at = body.checked_add(size)?.checked_add(size % 2)?;
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::time::Duration;

    use svarog_platform::process::Command;

    use super::{arguments, parsed};

    /// L'en-tête d'un WAV flottant à `channels` canaux, une note `LIST`
    /// devant ses données, comme ffmpeg l'écrit.
    fn header(channels: u16, samples: &[f32]) -> Vec<u8> {
        let mut bytes = b"RIFF\xff\xff\xff\xffWAVEfmt ".to_vec();
        bytes.extend_from_slice(&16_u32.to_le_bytes());
        bytes.extend_from_slice(&3_u16.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&48_000_u32.to_le_bytes());
        bytes.extend_from_slice(&(48_000 * 4 * u32::from(channels)).to_le_bytes());
        bytes.extend_from_slice(&(4 * channels).to_le_bytes());
        bytes.extend_from_slice(&32_u16.to_le_bytes());
        bytes.extend_from_slice(b"LIST\x05\x00\x00\x00INFOx\x00");
        bytes.extend_from_slice(b"data\xff\xff\xff\xff");
        for sample in samples {
            bytes.extend_from_slice(&sample.to_le_bytes());
        }
        bytes
    }

    #[test]
    fn the_samples_after_the_data_header_are_read_with_their_channels() {
        let decoded = parsed(&header(2, &[0.5, -0.25]));
        assert_eq!(
            decoded.map(|d| (d.channels, d.samples)),
            Some((2, vec![0.5, -0.25]))
        );
    }

    #[test]
    fn what_is_not_a_float_wav_is_none() {
        assert_eq!(parsed(b"hello"), None);
        assert_eq!(parsed(&header(6, &[0.0])), None);
    }

    #[test]
    fn the_command_reads_the_first_audio_stream_as_float_wav_on_stdout() {
        let line = Command::new("ffmpeg", arguments(Path::new("in.wav")), Duration::ZERO);
        assert_eq!(
            line.to_string(),
            "ffmpeg -v error -t 121 -i in.wav -map 0:a:0 -af \
             aformat=sample_fmts=flt:channel_layouts=mono|stereo -ar 48000 -c:a pcm_f32le \
             -f wav pipe:1"
        );
    }
}
