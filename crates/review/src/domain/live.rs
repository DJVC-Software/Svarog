//! Le mix en direct (SV-469) : ce que la fenêtre fait entendre d'une
//! scène, clip par clip, sans rien demander au serveur.
//!
//! **Une voix par clip qui sonne et se mixe** : sa source décodée lue de
//! `offset` sur l'intervalle `[start, end)` de la timeline, en
//! échantillons à 48 kHz, à un gain par canal — le volume et le
//! panoramique du clip, puis ceux de sa piste —, sous ses fondus
//! d'entrée et de sortie, des rampes droites comme l'`afade` du rendu
//! (`render/compile/level.rs`). Les produits commutent : l'ordre des
//! filtres du rendu n'y change rien.
//!
//! **Ce qui ne se mixe pas** — effets, vitesse ≠ ×1, envers, piste qui
//! baisse ou qui porte un fondu croisé — se rend par le serveur dans la
//! tige, sous la même règle (`mcp/src/tools/preview/play/live.rs`). Un
//! clip que la tige lue porte ne se mixe pas non plus, quoi qu'il soit
//! devenu : la tige d'avant le fait entendre jusqu'à la suivante, et il
//! ne s'entend pas deux fois.
//!
//! Le temps reste rationnel jusqu'ici : chaque borne se compte en
//! échantillons entiers, arrondis au plus proche comme `atrim` les lit.

use svarog_timeline::{Ratio, Timecode, TrackKind};

use super::playback::{Fallback, Source};
use super::scene::{Block, Lane, Scene};

/// Les échantillons par seconde du mix.
pub const RATE: i64 = 48_000;

/// Un clip lu de sa source.
#[derive(Debug, Clone, PartialEq)]
pub struct Voice {
    /// Le fichier de sa source décodée.
    pub source: String,
    /// Son premier échantillon sur la timeline.
    pub start: i64,
    /// L'échantillon qui suit son dernier.
    pub end: i64,
    /// L'échantillon de la source lu en `start`.
    pub offset: i64,
    /// Le gain du canal gauche, puis du droit.
    pub gains: [f32; 2],
    /// La durée du fondu d'entrée, en échantillons.
    pub rise: i64,
    /// La durée du fondu de sortie.
    pub fall: i64,
}

impl Voice {
    /// Le gain des fondus à l'échantillon `at` de la timeline.
    #[must_use]
    pub fn faded(&self, at: i64) -> f32 {
        let ramp = |done: i64, length: i64| {
            if length <= 0 || done >= length {
                return 1.0;
            }
            // Au plus 48 000 × la durée d'un clip : un f64 les tient sans
            // perte, et le gain d'un échantillon n'a pas besoin de plus.
            #[expect(clippy::cast_precision_loss, reason = "échantillons")]
            let part = done.max(0) as f64 / length as f64;
            #[expect(clippy::cast_possible_truncation, reason = "gain de 0 à 1")]
            let gain = part as f32;
            gain
        };
        ramp(at - self.start, self.rise) * ramp(self.end - at, self.fall)
    }
}

/// Les voix de `scene` qui se mixent en direct, leurs sources lues dans
/// `sources`, sans les clips de `skipped`, que la tige porte.
#[must_use]
pub fn voices(scene: &Scene, sources: &[Source], skipped: &[Fallback]) -> Vec<Voice> {
    let lanes = scene.lanes();
    let solo = lanes.iter().any(|lane| sounds(lane) && lane.solo);
    let heard = lanes
        .iter()
        .filter(|lane| sounds(lane) && !lane.muted && (lane.solo || !solo));
    let mut voices = Vec::new();
    for lane in heard.filter(|lane| lane.duck.is_none() && lane.fades.items().is_empty()) {
        for block in lane.clips.items() {
            if skipped.iter().any(|fallback| fallback.clip == block.id.0) {
                continue;
            }
            let file = block.media.as_ref().and_then(|media| {
                let source = sources.iter().find(|source| source.media == *media)?;
                source.file.clone()
            });
            if let Some(voice) = file.and_then(|file| voice(lane, block, file)) {
                voices.push(voice);
            }
        }
    }
    voices
}

/// La voix de `block`, sur `lane`, lu de `source` ; `None` s'il ne se
/// mixe pas en direct, ou qu'une borne ne se compte pas.
fn voice(lane: &Lane, block: &Block, source: String) -> Option<Voice> {
    let sound = block.sound.unwrap_or_default();
    let plain = block.speed.is_none_or(unit) && sound.effects.is_neutral() && !block.reverse;
    if !block.enabled || block.freeze || !plain {
        return None;
    }
    let [left, right] = panned(sound.pan);
    let [track_left, track_right] = panned(lane.pan);
    let level = f32::from(sound.volume) / 100.0 * f32::from(lane.volume) / 100.0;
    Some(Voice {
        source,
        start: samples(block.span.start())?,
        end: samples(block.span.end())?,
        offset: samples(block.source?.start())?,
        gains: [level * left * track_left, level * right * track_right],
        rise: samples(sound.fade_in)?,
        fall: samples(sound.fade_out)?,
    })
}

/// Une piste d'une nature qui porte du son.
const fn sounds(lane: &Lane) -> bool {
    matches!(lane.kind, TrackKind::Video | TrackKind::Audio)
}

/// Une vitesse de ×1.
fn unit(speed: Ratio) -> bool {
    speed.num() == i64::from(speed.den().get())
}

/// Les gains gauche et droit du panoramique `pan`, de −100 à 100, comme
/// [`Pan::gains`](svarog_timeline::Pan::gains) les donne au rendu.
fn panned(pan: i32) -> [f32; 2] {
    let lowered = 100_u16.saturating_sub(u16::try_from(pan.unsigned_abs()).unwrap_or(100));
    let lowered = f32::from(lowered) / 100.0;
    if pan < 0 {
        [1.0, lowered]
    } else {
        [lowered, 1.0]
    }
}

/// `at` en échantillons à [`RATE`], au plus proche.
#[must_use]
pub fn samples(at: Timecode) -> Option<i64> {
    let den = i128::from(at.den().get());
    let scaled = (i128::from(at.num()) * i128::from(RATE) * 2 + den).div_euclid(2 * den);
    i64::try_from(scaled).ok()
}

#[cfg(test)]
mod tests;
