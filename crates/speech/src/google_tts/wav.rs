//! La forme d'un WAV, lue dans son en-tête : fréquence, canaux, et sa
//! durée en échantillons, exacte.
//!
//! Le port veut une durée rationnelle ([`SynthOutput::duration`]) et rien
//! ici ne lance ffprobe. Un WAV est un `RIFF` de type `WAVE` fait de
//! blocs — un identifiant de quatre octets, une taille sur quatre, le
//! contenu, complété à une longueur paire : le bloc `fmt ` dit le format
//! (PCM), les canaux, la fréquence et la taille d'une trame ; le bloc
//! `data` porte les échantillons, et sa longueur divisée par la taille
//! d'une trame en est le compte. Une taille de `data` qui dépasse ce qui
//! reste — ou `0xFFFFFFFF`, ce qu'un encodeur écrit quand il ne la
//! connaît pas encore — vaut ce qui reste. Les autres blocs (`LIST`,
//! `fact`) sont sautés.
//!
//! [`SynthOutput::duration`]: crate::SynthOutput::duration

use std::num::{NonZeroU8, NonZeroU16, NonZeroU32};

use crate::error::Error;
use crate::voice::Provider;

/// `wFormatTag` du PCM entier, le seul que `LINEAR16` produit.
const PCM: u16 = 1;
/// Ce qu'un encodeur écrit comme taille quand il ne la connaît pas.
const UNKNOWN_SIZE: u32 = u32::MAX;
const TRUNCATED: &str = "WAV : bloc `fmt ` tronqué";

/// Ce qu'un WAV dit de lui-même.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct WavInfo {
    pub(super) sample_rate: NonZeroU32,
    pub(super) channels: NonZeroU8,
    /// Échantillons par canal.
    pub(super) samples: u64,
}

/// Lit l'en-tête et mesure `data`.
///
/// # Errors
///
/// [`Error::UnexpectedResponse`] si `bytes` n'est pas un `RIFF/WAVE`, s'il
/// lui manque `fmt ` ou `data`, ou si le format n'est pas du PCM à
/// canaux, fréquence et trame non nuls.
pub(super) fn inspect(bytes: &[u8]) -> Result<WavInfo, Error> {
    let unexpected = |detail: &str| Error::UnexpectedResponse {
        provider: Provider::GoogleTts,
        detail: detail.to_owned(),
    };
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err(unexpected("le corps n'est pas un WAV"));
    }
    let mut format: Option<Format> = None;
    let mut position = 12;
    while let Some(chunk) = Chunk::at(bytes, position) {
        match chunk.id {
            b"fmt " => format = Some(Format::parse(chunk.payload).map_err(unexpected)?),
            b"data" => {
                let format = format.ok_or_else(|| unexpected("WAV : `data` avant `fmt `"))?;
                let bytes = u64::try_from(chunk.payload.len()).unwrap_or(u64::MAX);
                return Ok(WavInfo {
                    sample_rate: format.sample_rate,
                    channels: format.channels,
                    samples: bytes / u64::from(format.block_align.get()),
                });
            }
            _ => {}
        }
        position = chunk.end;
    }
    Err(unexpected(if format.is_some() {
        "WAV sans bloc `data`"
    } else {
        "WAV sans bloc `fmt `"
    }))
}

/// Un bloc RIFF : son identifiant, son contenu borné à ce qui reste, et
/// où commence le suivant.
struct Chunk<'a> {
    id: &'a [u8],
    payload: &'a [u8],
    end: usize,
}

impl<'a> Chunk<'a> {
    fn at(bytes: &'a [u8], position: usize) -> Option<Self> {
        let header = bytes.get(position..position + 8)?;
        let declared = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
        let start = position + 8;
        let remaining = bytes.len().saturating_sub(start);
        let len = match usize::try_from(declared) {
            Ok(len) if declared != UNKNOWN_SIZE && len <= remaining => len,
            _ => remaining,
        };
        Some(Self {
            id: &header[..4],
            payload: &bytes[start..start + len],
            // Un contenu de longueur impaire est suivi d'un octet de
            // bourrage, hors de sa taille déclarée.
            end: start + len + (len & 1),
        })
    }
}

/// Le bloc `fmt ` : ce qu'on en lit.
struct Format {
    sample_rate: NonZeroU32,
    channels: NonZeroU8,
    /// Octets d'une trame, tous canaux : `nBlockAlign`.
    block_align: NonZeroU16,
}

impl Format {
    fn parse(payload: &[u8]) -> Result<Self, &'static str> {
        let field16 = |at: usize| {
            payload
                .get(at..at + 2)
                .map(|b| u16::from_le_bytes([b[0], b[1]]))
                .ok_or(TRUNCATED)
        };
        if field16(0)? != PCM {
            return Err("WAV : format autre que PCM");
        }
        let channels = field16(2)?;
        let sample_rate = payload
            .get(4..8)
            .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]))
            .ok_or(TRUNCATED)?;
        let block_align = field16(12)?;
        Ok(Self {
            sample_rate: NonZeroU32::new(sample_rate).ok_or("WAV : fréquence nulle")?,
            channels: u8::try_from(channels)
                .ok()
                .and_then(NonZeroU8::new)
                .ok_or("WAV : nombre de canaux hors bornes")?,
            block_align: NonZeroU16::new(block_align).ok_or("WAV : taille de trame nulle")?,
        })
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    /// Un WAV PCM 16 bits : `fmt `, un bloc `LIST` à sauter, puis `data`.
    fn wav(sample_rate: u32, channels: u8, samples: usize, data_size: Option<u32>) -> Vec<u8> {
        let block_align = u16::from(channels) * 2;
        let data_len = samples * usize::from(block_align);
        let declared = u32::try_from(data_len).unwrap_or(u32::MAX);
        let mut bytes = Vec::new();
        bytes.extend_from_slice(b"RIFF");
        bytes.extend_from_slice(&(48 + declared).to_le_bytes());
        bytes.extend_from_slice(b"WAVE");
        bytes.extend_from_slice(b"fmt ");
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&PCM.to_le_bytes());
        bytes.extend_from_slice(&u16::from(channels).to_le_bytes());
        bytes.extend_from_slice(&sample_rate.to_le_bytes());
        bytes.extend_from_slice(&(sample_rate * u32::from(block_align)).to_le_bytes());
        bytes.extend_from_slice(&block_align.to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        // Trois octets de contenu : le bourrage à une longueur paire est
        // exercé.
        bytes.extend_from_slice(b"LIST");
        bytes.extend_from_slice(&3u32.to_le_bytes());
        bytes.extend_from_slice(b"abc\0");
        bytes.extend_from_slice(b"data");
        bytes.extend_from_slice(&data_size.unwrap_or(declared).to_le_bytes());
        bytes.extend(std::iter::repeat_n(0, data_len));
        bytes
    }

    #[test]
    fn the_header_gives_the_rate_the_channels_and_the_sample_count() -> TestResult {
        assert_eq!(
            inspect(&wav(48_000, 1, 96_000, None))?,
            WavInfo {
                sample_rate: NonZeroU32::try_from(48_000)?,
                channels: NonZeroU8::MIN,
                samples: 96_000,
            }
        );
        let stereo = inspect(&wav(24_000, 2, 10, None))?;
        assert_eq!(stereo.channels, NonZeroU8::try_from(2)?);
        assert_eq!(stereo.samples, 10);
        Ok(())
    }

    #[test]
    fn an_unknown_or_oversized_data_length_counts_what_is_there() -> TestResult {
        assert_eq!(inspect(&wav(48_000, 1, 50, Some(u32::MAX)))?.samples, 50);
        assert_eq!(inspect(&wav(48_000, 1, 50, Some(1_000_000)))?.samples, 50);
        assert_eq!(inspect(&wav(48_000, 1, 50, Some(20)))?.samples, 10);
        Ok(())
    }

    #[test]
    fn what_is_not_a_pcm_wav_is_refused_with_the_reason() {
        let detail = |bytes: &[u8]| match inspect(bytes) {
            Err(Error::UnexpectedResponse { detail, .. }) => detail,
            other => format!("{other:?}"),
        };
        assert_eq!(detail(b"ID3"), "le corps n'est pas un WAV");
        assert_eq!(detail(b"RIFF\0\0\0\0WAVE"), "WAV sans bloc `fmt `");
        let mut no_data = wav(48_000, 1, 0, None);
        no_data.truncate(no_data.len() - 8);
        assert_eq!(detail(&no_data), "WAV sans bloc `data`");
        let mut float = wav(48_000, 1, 1, None);
        float[20] = 3;
        assert_eq!(detail(&float), "WAV : format autre que PCM");
        let mut silent_rate = wav(48_000, 1, 1, None);
        silent_rate[24..28].copy_from_slice(&[0; 4]);
        assert_eq!(detail(&silent_rate), "WAV : fréquence nulle");
        let mut no_channel = wav(48_000, 1, 1, None);
        no_channel[22] = 0;
        assert_eq!(detail(&no_channel), "WAV : nombre de canaux hors bornes");
        let mut short_fmt = wav(48_000, 1, 1, None);
        short_fmt[16] = 8;
        assert_eq!(detail(&short_fmt), "WAV : bloc `fmt ` tronqué");
    }
}
