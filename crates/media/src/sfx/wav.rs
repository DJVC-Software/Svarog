//! L'écriture d'un bruitage en WAV : PCM 16 bits, 48 kHz, mono pour un son
//! généré, mono ou stéréo pour un son rangé (SV-489) ; l'en-tête de
//! 44 octets que tout lecteur et ffmpeg lisent, sans métadonnée datée qui
//! ferait différer deux générations.

use super::dsp::RATE;

/// Les octets du fichier WAV de `pcm`, mono.
pub(super) fn encoded(pcm: &[i16]) -> Vec<u8> {
    interleaved(pcm, 1)
}

/// Les octets du fichier WAV de `pcm`, ses `channels` canaux entrelacés.
pub(super) fn interleaved(pcm: &[i16], channels: u16) -> Vec<u8> {
    // Un bruitage tient en quelques secondes : sa longueur en octets tient
    // en 32 bits, et la saturer ne peut tromper qu'un son de six heures.
    let data = u32::try_from(pcm.len() * 2).unwrap_or(u32::MAX);
    let mut bytes = Vec::with_capacity(44 + pcm.len() * 2);
    bytes.extend_from_slice(b"RIFF");
    bytes.extend_from_slice(&(36 + data).to_le_bytes());
    bytes.extend_from_slice(b"WAVEfmt ");
    bytes.extend_from_slice(&16_u32.to_le_bytes());
    // PCM, deux octets par échantillon, seize bits.
    let block = 2 * channels;
    bytes.extend_from_slice(&1_u16.to_le_bytes());
    bytes.extend_from_slice(&channels.to_le_bytes());
    bytes.extend_from_slice(&RATE.to_le_bytes());
    bytes.extend_from_slice(&(RATE * u32::from(block)).to_le_bytes());
    bytes.extend_from_slice(&block.to_le_bytes());
    bytes.extend_from_slice(&16_u16.to_le_bytes());
    bytes.extend_from_slice(b"data");
    bytes.extend_from_slice(&data.to_le_bytes());
    for sample in pcm {
        bytes.extend_from_slice(&sample.to_le_bytes());
    }
    bytes
}
