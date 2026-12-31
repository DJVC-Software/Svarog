//! La forme d'un flux MP3, lue dans ses en-têtes de trame : fréquence,
//! canaux, et sa durée en échantillons, exacte.
//!
//! Le port veut une durée rationnelle ([`SynthOutput::duration`]) et rien
//! ici ne lance ffprobe : le crate `media` le fait, et la conversion
//! (SV-061) viendra par lui. Un MP3 à débit constant se mesure sans le
//! décoder : chaque trame Layer III porte 1 152 échantillons (MPEG-1) ou
//! 576 (MPEG-2, 2.5), et sa longueur en octets se déduit de son en-tête de
//! quatre octets. On saute l'étiquette `ID3v2` en tête, la trame `Xing` ou
//! `Info` qu'un encodeur met en premier — elle décrit le flux, elle ne
//! sonne pas — et on s'arrête au premier octet qui n'est plus une trame,
//! ce qui couvre l'étiquette `ID3v1` de fin. Le retard d'encodeur, un
//! millier d'échantillons, n'est pas retranché : c'est sous la tolérance de
//! l'ajustement (SV-103).
//!
//! [`SynthOutput::duration`]: crate::SynthOutput::duration

use std::num::{NonZeroU8, NonZeroU32};

use crate::error::Error;
use crate::voice::Provider;

/// Débits Layer III en kbit/s, par indice d'en-tête ; `0` est « libre »
/// et l'indice 15 est interdit, ni l'un ni l'autre n'est une trame.
const MPEG1_BITRATES: [u32; 16] = [
    0, 32, 40, 48, 56, 64, 80, 96, 112, 128, 160, 192, 224, 256, 320, 0,
];
const MPEG2_BITRATES: [u32; 16] = [
    0, 8, 16, 24, 32, 40, 48, 56, 64, 80, 96, 112, 128, 144, 160, 0,
];
/// Fréquences d'échantillonnage par indice, pour MPEG-1, MPEG-2, MPEG-2.5.
const MPEG1_RATES: [u32; 3] = [44_100, 48_000, 32_000];
const MPEG2_RATES: [u32; 3] = [22_050, 24_000, 16_000];
const MPEG25_RATES: [u32; 3] = [11_025, 12_000, 8_000];

/// Ce qu'un flux MP3 dit de lui-même.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Mp3Info {
    pub(super) sample_rate: NonZeroU32,
    pub(super) channels: NonZeroU8,
    /// Échantillons par canal, toutes trames sonores comprises.
    pub(super) samples: u64,
}

/// Parcourt les trames de `bytes`.
///
/// # Errors
///
/// [`Error::UnexpectedResponse`] si aucune trame Layer III n'ouvre le
/// flux, étiquette `ID3v2` sautée.
pub(super) fn inspect(bytes: &[u8]) -> Result<Mp3Info, Error> {
    let mut position = id3v2_length(bytes);
    let mut info: Option<Mp3Info> = None;
    while let Some(frame) = bytes.get(position..).and_then(Frame::parse) {
        let payload = bytes.get(position + Frame::HEADER_LEN..position + frame.len);
        let sounds = info.is_some() || !frame.is_stream_info(payload);
        let current = info.get_or_insert(Mp3Info {
            sample_rate: frame.sample_rate,
            channels: frame.channels,
            samples: 0,
        });
        if sounds {
            current.samples += u64::from(frame.samples);
        }
        position += frame.len;
    }
    info.ok_or_else(|| Error::UnexpectedResponse {
        provider: Provider::ElevenLabs,
        detail: "le corps n'est pas un flux MP3".to_owned(),
    })
}

/// Octets de l'étiquette `ID3v2` en tête, zéro s'il n'y en a pas : `ID3`,
/// deux octets de version, un de fanions, quatre de taille « synchsafe »
/// (sept bits par octet), plus dix de pied si le fanion 0x10 le dit.
fn id3v2_length(bytes: &[u8]) -> usize {
    let Some(header) = bytes.get(..10) else {
        return 0;
    };
    if &header[..3] != b"ID3" {
        return 0;
    }
    let size = header[6..10]
        .iter()
        .fold(0usize, |acc, byte| (acc << 7) | usize::from(byte & 0x7F));
    let footer = if header[5] & 0x10 == 0 { 0 } else { 10 };
    10 + size + footer
}

/// Une trame Layer III, lue dans son en-tête.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct Frame {
    len: usize,
    samples: u32,
    sample_rate: NonZeroU32,
    channels: NonZeroU8,
    mpeg1: bool,
}

impl Frame {
    const HEADER_LEN: usize = 4;

    /// `None` si les quatre premiers octets ne sont pas un en-tête Layer
    /// III complet, à débit et fréquence connus.
    fn parse(bytes: &[u8]) -> Option<Self> {
        let header = u32::from_be_bytes(bytes.get(..Self::HEADER_LEN)?.try_into().ok()?);
        if header >> 21 != 0x7FF {
            return None;
        }
        let version = (header >> 19) & 0b11;
        let layer = (header >> 17) & 0b11;
        if version == 0b01 || layer != 0b01 {
            return None;
        }
        let bitrate_index = usize::try_from((header >> 12) & 0b1111).ok()?;
        let rate_index = usize::try_from((header >> 10) & 0b11).ok()?;
        let padding = usize::try_from((header >> 9) & 1).ok()?;
        let mono = (header >> 6) & 0b11 == 0b11;
        let (bitrates, rates, samples) = match version {
            0b11 => (&MPEG1_BITRATES, &MPEG1_RATES, 1_152),
            0b10 => (&MPEG2_BITRATES, &MPEG2_RATES, 576),
            _ => (&MPEG2_BITRATES, &MPEG25_RATES, 576),
        };
        let bitrate = NonZeroU32::new(bitrates[bitrate_index] * 1_000)?;
        let sample_rate = NonZeroU32::new(*rates.get(rate_index)?)?;
        // Octets par trame : échantillons / 8 × débit / fréquence, plus
        // l'octet de bourrage ; la division entière est celle de la norme.
        let len = usize::try_from(samples / 8 * bitrate.get() / sample_rate.get()).ok()? + padding;
        Some(Self {
            len,
            samples,
            sample_rate,
            channels: if mono {
                NonZeroU8::MIN
            } else {
                NonZeroU8::MIN.saturating_add(1)
            },
            mpeg1: version == 0b11,
        })
    }

    /// `Xing` ou `Info` derrière l'information latérale : la première
    /// trame d'un encodeur, muette.
    fn is_stream_info(&self, payload: Option<&[u8]>) -> bool {
        let side_info = match (self.mpeg1, self.channels.get()) {
            (true, 1) => 17,
            (true, _) => 32,
            (false, 1) => 9,
            (false, _) => 17,
        };
        payload
            .and_then(|payload| payload.get(side_info..side_info + 4))
            .is_some_and(|tag| tag == b"Xing" || tag == b"Info")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Une trame de zéros derrière un en-tête : `version` et `mono` comme
    /// dans l'en-tête, indices de débit et de fréquence donnés.
    fn frame(version: u32, indexes: (u32, u32), padding: bool, mono: bool) -> Vec<u8> {
        let (bitrate_index, rate_index) = indexes;
        let header = 0xFFE0_0000
            | (version << 19)
            | (0b01 << 17)
            | (bitrate_index << 12)
            | (rate_index << 10)
            | (u32::from(padding) << 9)
            | (if mono { 0b11 } else { 0b00 } << 6);
        let parsed = Frame::parse(&header.to_be_bytes())
            .unwrap_or_else(|| unreachable!("un en-tête construit par le test est une trame"));
        let mut bytes = header.to_be_bytes().to_vec();
        bytes.resize(parsed.len, 0);
        bytes
    }

    /// MPEG-1, 128 kbit/s, 44,1 kHz : ce que le service rend.
    fn mpeg1_44100_128(padding: bool) -> Vec<u8> {
        frame(0b11, (9, 0), padding, true)
    }

    #[test]
    fn ten_mpeg1_frames_at_44100_hz_carry_11520_samples() -> Result<(), Error> {
        let mut bytes = Vec::new();
        for _ in 0..10 {
            bytes.extend(mpeg1_44100_128(false));
        }
        let info = inspect(&bytes)?;
        assert_eq!(info.sample_rate.get(), 44_100);
        assert_eq!(info.channels.get(), 1);
        assert_eq!(info.samples, 11_520);
        // 144 000 × 128 / 44 100 = 417 octets, sans bourrage.
        assert_eq!(bytes.len(), 4_170);
        Ok(())
    }

    #[test]
    fn padding_lengthens_a_frame_by_one_byte_so_the_next_is_still_found() -> Result<(), Error> {
        let mut bytes = mpeg1_44100_128(true);
        assert_eq!(bytes.len(), 418);
        bytes.extend(mpeg1_44100_128(false));
        assert_eq!(inspect(&bytes)?.samples, 2_304);
        Ok(())
    }

    #[test]
    fn the_id3v2_tag_and_the_info_frame_are_skipped_the_id3v1_tag_stops() -> Result<(), Error> {
        // ID3v2.4, sans pied, corps de 300 octets : 0b10 << 7 | 0b0101100.
        let mut bytes = vec![b'I', b'D', b'3', 4, 0, 0, 0, 0, 0x02, 0x2C];
        bytes.extend(std::iter::repeat_n(0xAA, 300));
        let mut info_frame = mpeg1_44100_128(false);
        info_frame[4 + 17..4 + 21].copy_from_slice(b"Info");
        bytes.extend(info_frame);
        bytes.extend(mpeg1_44100_128(false));
        bytes.extend(mpeg1_44100_128(false));
        bytes.extend(b"TAG");
        bytes.extend(std::iter::repeat_n(0, 125));
        assert_eq!(inspect(&bytes)?.samples, 2_304);
        Ok(())
    }

    #[test]
    fn mpeg2_frames_carry_576_samples_and_stereo_is_two_channels() -> Result<(), Error> {
        // MPEG-2, 32 kbit/s, 22,05 kHz, stéréo : 72 000 × 32 / 22 050 = 104.
        let bytes = [
            frame(0b10, (4, 0), false, false),
            frame(0b10, (4, 0), false, false),
        ]
        .concat();
        assert_eq!(bytes.len(), 208);
        let info = inspect(&bytes)?;
        assert_eq!(info.sample_rate.get(), 22_050);
        assert_eq!(info.channels.get(), 2);
        assert_eq!(info.samples, 1_152);
        Ok(())
    }

    #[test]
    fn a_body_that_is_not_mp3_is_refused() {
        for body in [
            &b""[..],
            b"{\"detail\":\"oops\"}",
            b"ID3",
            &[0xFF, 0xFB][..],
        ] {
            let refused = inspect(body).map_err(|error| error.to_string());
            assert_eq!(
                refused,
                Err("ElevenLabs : réponse inattendue, le corps n'est pas un flux MP3".to_owned()),
                "{body:?}"
            );
        }
    }
}
