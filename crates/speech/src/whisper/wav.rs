//! L'audio que whisper admet : un WAV PCM 16 bits, mono, à 16 kHz — ce
//! que `media` extrait d'une vidéo (SV-061, `-ac 1 -ar 16000 -c:a
//! pcm_s16le`). Rien n'est converti ici : un autre format est refusé avec
//! ce que l'en-tête en dit, et c'est à l'appelant de passer par `media`.
//!
//! Un WAV est un `RIFF` de type `WAVE` fait de blocs — identifiant sur
//! quatre octets, taille sur quatre, contenu complété à une longueur
//! paire. `fmt ` dit le format, `data` porte les échantillons ; les autres
//! (`LIST`, que ffmpeg écrit) sont sautés. Une taille de `data` qui
//! dépasse ce qui reste vaut ce qui reste, comme dans `google_tts/wav.rs`,
//! dont ce lecteur ne reprend pas le code : celui-là ne mesure qu'une
//! durée, pour un seul service, derrière sa feature.

/// `wFormatTag` du PCM entier.
const PCM: u16 = 1;
/// Ce que whisper.cpp attend (`WHISPER_SAMPLE_RATE`).
const SAMPLE_RATE: u32 = 16_000;
const EXPECTED: &str = "attendu PCM 16 bits, 16000 Hz, 1 canal";

/// Les échantillons de `bytes`, un WAV PCM 16 bits mono à 16 kHz.
///
/// # Errors
///
/// Ce qui empêche de les lire, en une phrase : pas un WAV, bloc manquant,
/// autre format que celui attendu, aucun échantillon.
pub(super) fn samples(bytes: &[u8]) -> Result<Vec<i16>, String> {
    if bytes.get(..4) != Some(b"RIFF") || bytes.get(8..12) != Some(b"WAVE") {
        return Err("pas un WAV (RIFF/WAVE)".to_owned());
    }
    let mut format_checked = false;
    let mut position = 12;
    while let Some((id, payload, next)) = chunk(bytes, position) {
        match id {
            b"fmt " => {
                check_format(payload)?;
                format_checked = true;
            }
            b"data" if format_checked => return decode(payload),
            b"data" => return Err("WAV : `data` avant `fmt `".to_owned()),
            _ => {}
        }
        position = next;
    }
    Err(if format_checked {
        "WAV sans bloc `data`".to_owned()
    } else {
        "WAV sans bloc `fmt `".to_owned()
    })
}

/// Le bloc à `position` : son identifiant, son contenu borné à ce qui
/// reste, et où commence le suivant.
fn chunk(bytes: &[u8], position: usize) -> Option<(&[u8], &[u8], usize)> {
    let header = bytes.get(position..position.checked_add(8)?)?;
    let declared = u32::from_le_bytes([header[4], header[5], header[6], header[7]]);
    let start = position + 8;
    let remaining = bytes.len() - start;
    let len = usize::try_from(declared).map_or(remaining, |len| len.min(remaining));
    // Un contenu de longueur impaire est suivi d'un octet de bourrage.
    Some((
        &header[..4],
        &bytes[start..start + len],
        start + len + (len & 1),
    ))
}

fn check_format(payload: &[u8]) -> Result<(), String> {
    let field16 = |at: usize| {
        payload
            .get(at..at + 2)
            .map(|b| u16::from_le_bytes([b[0], b[1]]))
    };
    let rate = payload
        .get(4..8)
        .map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]));
    let (Some(tag), Some(channels), Some(rate), Some(bits)) =
        (field16(0), field16(2), rate, field16(14))
    else {
        return Err("WAV : bloc `fmt ` tronqué".to_owned());
    };
    if (tag, channels, rate, bits) == (PCM, 1, SAMPLE_RATE, 16) {
        return Ok(());
    }
    let kind = if tag == PCM {
        "PCM".to_owned()
    } else {
        format!("format {tag:#06x}")
    };
    let layout = if channels == 1 { "canal" } else { "canaux" };
    Err(format!(
        "WAV {kind} {bits} bits, {rate} Hz, {channels} {layout} ; {EXPECTED}"
    ))
}

fn decode(payload: &[u8]) -> Result<Vec<i16>, String> {
    // Un octet orphelin en fin de `data` n'est pas un échantillon : il
    // reste hors des paires.
    let (pairs, _orphan) = payload.as_chunks::<2>();
    let samples: Vec<i16> = pairs.iter().map(|pair| i16::from_le_bytes(*pair)).collect();
    if samples.is_empty() {
        return Err("WAV sans échantillon".to_owned());
    }
    Ok(samples)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un WAV écrit à la main : `fmt `, un bloc `LIST` de longueur impaire
    /// à sauter, puis `data`.
    fn wav(tag: u16, channels: u16, rate: u32, samples: &[i16]) -> Vec<u8> {
        let data: Vec<u8> = samples.iter().flat_map(|s| s.to_le_bytes()).collect();
        let mut bytes = b"RIFF\0\0\0\0WAVEfmt ".to_vec();
        bytes.extend_from_slice(&16u32.to_le_bytes());
        bytes.extend_from_slice(&tag.to_le_bytes());
        bytes.extend_from_slice(&channels.to_le_bytes());
        bytes.extend_from_slice(&rate.to_le_bytes());
        bytes.extend_from_slice(&(rate * 2 * u32::from(channels)).to_le_bytes());
        bytes.extend_from_slice(&(2 * channels).to_le_bytes());
        bytes.extend_from_slice(&16u16.to_le_bytes());
        bytes.extend_from_slice(b"LIST\x03\0\0\0abc\0data");
        let len = u32::try_from(data.len()).unwrap_or(u32::MAX);
        bytes.extend_from_slice(&len.to_le_bytes());
        bytes.extend_from_slice(&data);
        bytes
    }

    #[test]
    fn a_16_khz_mono_pcm_wav_gives_its_samples_in_order() {
        let expected = [0, 1, -1, i16::MAX, i16::MIN, 1234];
        assert_eq!(
            samples(&wav(1, 1, 16_000, &expected)),
            Ok(expected.to_vec())
        );
    }

    #[test]
    fn a_data_length_past_the_end_counts_what_is_there() {
        let mut bytes = wav(1, 1, 16_000, &[7, 8, 9]);
        let at = bytes.len() - 10;
        bytes[at..at + 4].copy_from_slice(&u32::MAX.to_le_bytes());
        // Un octet orphelin après les trois échantillons.
        bytes.push(0x55);
        assert_eq!(samples(&bytes), Ok(vec![7, 8, 9]));
    }

    #[test]
    fn another_rate_or_layout_is_refused_with_what_the_header_says() {
        let refused = |tag, channels, rate| samples(&wav(tag, channels, rate, &[0, 0]));
        assert_eq!(
            refused(1, 2, 44_100),
            Err(
                "WAV PCM 16 bits, 44100 Hz, 2 canaux ; attendu PCM 16 bits, 16000 Hz, 1 canal"
                    .to_owned()
            )
        );
        assert_eq!(
            refused(1, 1, 48_000),
            Err(
                "WAV PCM 16 bits, 48000 Hz, 1 canal ; attendu PCM 16 bits, 16000 Hz, 1 canal"
                    .to_owned()
            )
        );
        assert_eq!(
            refused(3, 1, 16_000),
            Err(concat!(
                "WAV format 0x0003 16 bits, 16000 Hz, 1 canal ; ",
                "attendu PCM 16 bits, 16000 Hz, 1 canal"
            )
            .to_owned())
        );
    }

    #[test]
    fn what_is_not_a_readable_wav_is_refused_with_the_reason() {
        assert_eq!(
            samples(b"ID3\x04"),
            Err("pas un WAV (RIFF/WAVE)".to_owned())
        );
        assert_eq!(
            samples(b"RIFF\0\0\0\0WAVE"),
            Err("WAV sans bloc `fmt `".to_owned())
        );
        let mut no_data = wav(1, 1, 16_000, &[]);
        no_data.truncate(no_data.len() - 8);
        assert_eq!(samples(&no_data), Err("WAV sans bloc `data`".to_owned()));
        assert_eq!(
            samples(&wav(1, 1, 16_000, &[])),
            Err("WAV sans échantillon".to_owned())
        );
        let mut short_fmt = wav(1, 1, 16_000, &[0]);
        short_fmt[16] = 8;
        assert_eq!(
            samples(&short_fmt),
            Err("WAV : bloc `fmt ` tronqué".to_owned())
        );
    }
}
