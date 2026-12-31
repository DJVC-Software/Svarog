//! Les effets du son d'un clip (SV-414), posés sur sa branche avant son
//! volume, dans l'ordre d'une tranche de console : nettoyer, couper,
//! colorer, tenir.
//!
//! ```text
//! [a5]afftdn=nr=16:nf=-50[a6];
//! [a6]highpass=f=80[a7];[a7]equalizer=f=3000:t=q:w=1:g=4[a8];
//! [a8]bass=g=6:f=100[a9];[a9]equalizer=f=1000:t=q:w=1:g=-3[a10];
//! [a10]treble=g=2:f=8000[a11];
//! [a11]acompressor=threshold=-20dB:ratio=4.50:attack=5:release=100:makeup=7dB[a12]
//! ```
//!
//! - **Réduction de bruit** : `afftdn`, la réduction (`nr`) croît avec la
//!   force, jusqu'à 40 dB, sur un plancher de bruit à −50 dB.
//! - **Voix claire** : un passe-haut à 80 Hz ôte les grondements et le
//!   souffle des graves, une bosse de 4 dB à 3 kHz relève la présence —
//!   la « Clarté » de Premiere.
//! - **Égaliseur** : `bass` (100 Hz) et `treble` (8 kHz) en plateaux,
//!   `equalizer` en cloche à 1 kHz, au gain entier du domaine.
//! - **Compresseur** : `acompressor`, le seuil descend de −10 à −30 dB et
//!   le ratio monte de 1 à 8 avec la force ; le gain de rattrapage rend la
//!   moitié de ce qu'un son à pleine échelle perd. Un son fort en sort
//!   plus bas, un son faible plus haut : l'écart se resserre.
//!
//! Chaque effet à son neutre n'ajoute aucun nœud : un clip sans effet
//! garde le graphe qu'il avait.

use svarog_timeline::ClipEffects;

use crate::graph::AudioLabel;

use super::Builder;

/// La réduction de bruit la plus forte, en décibels.
const DENOISE_MAX: i32 = 40;

impl Builder<'_> {
    /// `[label]` sous les effets `effects` ; telle quelle sans effet.
    pub(super) fn affected(&mut self, effects: &ClipEffects, label: AudioLabel) -> AudioLabel {
        let mut affected = label;
        let denoise = effects.denoise.value();
        if denoise > 0 {
            let reduction = (denoise * DENOISE_MAX / 100).max(1);
            let args = [("nr", reduction.to_string()), ("nf", "-50".to_owned())];
            affected = self.audio_node("afftdn", args, affected);
        }
        if effects.clear_voice {
            affected = self.audio_node("highpass", [("f", "80")], affected);
            affected = self.bell(3000, 4, affected);
        }
        affected = self.shelf("bass", (effects.low.value(), 100), affected);
        if effects.mid.value() != 0 {
            affected = self.bell(1000, effects.mid.value(), affected);
        }
        affected = self.shelf("treble", (effects.high.value(), 8000), affected);
        self.compressed(effects.compress.value(), affected)
    }

    /// `[label]` sous le plateau `name` de `gain` dB à `frequency` Hz ;
    /// telle quelle à 0 dB.
    fn shelf(
        &mut self,
        name: &str,
        (gain, frequency): (i32, i32),
        label: AudioLabel,
    ) -> AudioLabel {
        if gain == 0 {
            return label;
        }
        let args = [("g", gain.to_string()), ("f", frequency.to_string())];
        self.audio_node(name, args, label)
    }

    /// `[label]` sous une cloche d'une octave de `gain` dB à `frequency` Hz.
    fn bell(&mut self, frequency: i32, gain: i32, label: AudioLabel) -> AudioLabel {
        let args = [
            ("f", frequency.to_string()),
            ("t", "q".to_owned()),
            ("w", "1".to_owned()),
            ("g", gain.to_string()),
        ];
        self.audio_node("equalizer", args, label)
    }

    /// `[label]` sous le compresseur de force `strength` ; telle quelle à 0.
    fn compressed(&mut self, strength: i32, label: AudioLabel) -> AudioLabel {
        if strength == 0 {
            return label;
        }
        let depth = 10 + strength / 5;
        let ratio = 100 + strength * 7;
        // Ce qu'un son à 0 dBFS perd : `depth × (1 − 1/ratio)`, dont on
        // rend la moitié, en décibels entiers.
        let makeup = depth * strength * 7 / ratio / 2;
        let args = [
            ("threshold", format!("-{depth}dB")),
            ("ratio", format!("{}.{:02}", ratio / 100, ratio % 100)),
            ("attack", "5".to_owned()),
            ("release", "100".to_owned()),
            ("makeup", format!("{makeup}dB")),
        ];
        self.audio_node("acompressor", args, label)
    }
}
