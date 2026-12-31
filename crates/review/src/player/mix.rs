//! Le mix d'un bloc (SV-469) : chaque voix lue de sa source à l'instant
//! qu'elle joue, à son gain et sous ses fondus, ajoutée aux autres, la
//! tige par-dessus ; comme l'`amix` du rendu, sans normalisation, en
//! flottant, puis passé par le gain du master (SV-475, `loudness.rs`) et
//! ramené en 16 bits comme ffmpeg l'écrit.
//!
//! **Rien ne s'alloue ici** : les tampons sont ceux du fil du mix, pris
//! une fois avant sa boucle, et le mix lu y est tenu par compte de
//! références (`slot.rs`).

use std::sync::Arc;

use super::pcm::{FRAME_BYTES, Pcm};
use crate::domain::Voice;

/// Ce qui se mixe : les voix et leurs sources ouvertes, la tige, et le
/// gain du master.
#[derive(Debug, Default, Clone)]
pub(super) struct Mix {
    pub(super) voices: Vec<(Voice, Arc<Pcm>)>,
    /// La tige, lue depuis le début de la timeline.
    pub(super) stem: Option<Arc<Pcm>>,
    /// Le gain du master, en centièmes de dB ; nul sans master.
    pub(super) gain: i32,
}

/// Les tampons d'un bloc : le mix en flottant, les octets lus d'une
/// source, et, pour les épreuves qui mixent un bloc d'un trait, ceux
/// écrits au haut-parleur ; le fil du mix a les siens (`live.rs`).
pub(super) struct Buffers {
    pub(super) sum: Vec<f32>,
    pub(super) read: Vec<u8>,
    #[cfg(test)]
    pub(super) out: Vec<u8>,
}

impl Buffers {
    /// Les tampons de `frames` échantillons stéréo.
    pub(super) fn new(frames: usize) -> Self {
        Self {
            sum: vec![0.0; frames * 2],
            read: vec![0; frames * FRAME_BYTES],
            #[cfg(test)]
            out: vec![0; frames * FRAME_BYTES],
        }
    }
}

impl Mix {
    /// Les `frames` échantillons depuis l'échantillon `first` de la
    /// timeline, mixés, passés par le gain du master et écrits en 16 bits
    /// dans `buffers.out` ; rend les octets écrits.
    #[cfg(test)]
    pub(super) fn block(&self, first: i64, frames: usize, buffers: &mut Buffers) -> usize {
        self.summed(first, frames, buffers);
        self.finished(&buffers.sum[..frames * 2], &mut buffers.out)
    }

    /// `sum`, mixé en flottant, passé par le gain du master et écrit en
    /// 16 bits dans `out` ; rend les octets écrits. Ce que le fil du mix
    /// fait du bloc que le chemin a lu (SV-481, `tread.rs`).
    pub(super) fn finished(&self, sum: &[f32], out: &mut [u8]) -> usize {
        let gain = 10f32.powf(f32::from(i16::try_from(self.gain).unwrap_or(0)) / 2000.0);
        written(sum, gain, out)
    }

    /// Les mêmes échantillons mixés en flottant, avant le master : ce que
    /// la mesure de sonie lit (`loudness.rs`).
    pub(super) fn summed<'a>(
        &self,
        first: i64,
        frames: usize,
        buffers: &'a mut Buffers,
    ) -> &'a [f32] {
        let sum = &mut buffers.sum[..frames * 2];
        sum.fill(0.0);
        let last = first + i64::try_from(frames).unwrap_or(0);
        for (voice, pcm) in &self.voices {
            let (low, high) = (first.max(voice.start), last.min(voice.end));
            if low >= high {
                continue;
            }
            let wanted = usize::try_from(high - low).unwrap_or(0) * FRAME_BYTES;
            let read = pcm.read(
                voice.offset + low - voice.start,
                &mut buffers.read[..wanted],
            );
            let skip = usize::try_from(low - first).unwrap_or(0);
            add(
                Some(voice),
                (low, skip),
                &buffers.read[..read * FRAME_BYTES],
                sum,
            );
        }
        if let Some(stem) = &self.stem {
            let read = stem.read(first, &mut buffers.read[..frames * FRAME_BYTES]);
            add(None, (first, 0), &buffers.read[..read * FRAME_BYTES], sum);
        }
        &buffers.sum[..frames * 2]
    }
}

/// Les échantillons `pcm` de `voice` — de la tige, tels quels, sans
/// voix —, le premier à l'instant `at` de la timeline et au rang `skip`
/// du bloc, ajoutés à `sum`.
fn add(voice: Option<&Voice>, (at, skip): (i64, usize), pcm: &[u8], sum: &mut [f32]) {
    let (frames, _) = pcm.as_chunks::<FRAME_BYTES>();
    for (rank, frame) in frames.iter().enumerate() {
        let index = i64::try_from(rank).unwrap_or(0);
        let gains = voice.map_or([1.0, 1.0], |voice| {
            let fade = voice.faded(at + index);
            [voice.gains[0] * fade, voice.gains[1] * fade]
        });
        let slot = (skip + rank) * 2;
        for (channel, gain) in gains.into_iter().enumerate() {
            let bytes = [frame[channel * 2], frame[channel * 2 + 1]];
            let sample = f32::from(i16::from_le_bytes(bytes)) / 32_768.0;
            sum[slot + channel] += sample * gain;
        }
    }
}

/// `sum` au gain `gain` écrit en 16 bits dans `out`, comme ffmpeg
/// convertit le flottant : à l'entier le plus proche de `x × 32 768`,
/// borné. Rend les octets écrits.
fn written(sum: &[f32], gain: f32, out: &mut [u8]) -> usize {
    for (sample, bytes) in sum.iter().zip(out.as_chunks_mut::<2>().0) {
        let sample = sample * gain;
        // Borné à la plage de `i16` avant la conversion, qui n'a donc
        // rien à tronquer.
        #[expect(clippy::cast_possible_truncation, reason = "borné à i16")]
        let value = (sample * 32_768.0).round().clamp(-32_768.0, 32_767.0) as i16;
        bytes.copy_from_slice(&value.to_le_bytes());
    }
    sum.len() * 2
}

#[cfg(test)]
mod tests;
