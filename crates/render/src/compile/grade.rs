//! La couleur d'un clip corrigée (SV-397), sur son image ramenée au cadre
//! et **avant** que rien ne s'y ajoute : le noir du `pad` d'une source
//! d'un autre format, ou le fond d'un clip transformé (`image.rs`), ne
//! s'éclaircissent pas avec elle.
//!
//! ```text
//! [v5]eq=brightness=B:contrast=C:saturation=S:gamma=G[v6];
//! [v6]colortemperature=temperature=K[v7]
//! ```
//!
//! `eq` porte les quatre rapports, écrits en décimal depuis leurs
//! centièmes — ses bornes sont celles du domaine : luminosité de −1 à 1,
//! contraste de 0 à 2, saturation de 0 à 3, gamma de 0,1 à 10 ;
//! `colortemperature` la température en kelvins. Chacun n'est posé que
//! s'il change quelque chose : un clip neutre garde son graphe d'avant.

use svarog_timeline::ColorGrade;

use crate::graph::VideoLabel;

use super::Builder;

impl Builder<'_> {
    /// `[label]` corrigé par `color`, ou tel quel s'il est neutre.
    pub(super) fn graded(&mut self, label: VideoLabel, color: ColorGrade) -> VideoLabel {
        let neutral = ColorGrade::NEUTRAL;
        let mut out = label;
        let levels = [
            (color.brightness.value(), neutral.brightness.value()),
            (color.contrast.value(), neutral.contrast.value()),
            (color.saturation.value(), neutral.saturation.value()),
            (color.gamma.value(), neutral.gamma.value()),
        ];
        if levels.iter().any(|(value, neutral)| value != neutral) {
            let args = [
                ("brightness", hundredths(color.brightness.value())),
                ("contrast", hundredths(color.contrast.value())),
                ("saturation", hundredths(color.saturation.value())),
                ("gamma", hundredths(color.gamma.value())),
            ];
            out = self.video_node("eq", args, out);
        }
        if color.temperature != neutral.temperature {
            let kelvins = color.temperature.value().to_string();
            out = self.video_node("colortemperature", [("temperature", kelvins)], out);
        }
        out
    }
}

/// `value` centièmes en décimal à deux chiffres : `-0.05`, `1.25` ; les
/// effets de l'image (`picture.rs`) l'écrivent aussi.
pub(super) fn hundredths(value: i32) -> String {
    let sign = if value < 0 { "-" } else { "" };
    let magnitude = value.unsigned_abs();
    format!("{sign}{}.{:02}", magnitude / 100, magnitude % 100)
}

#[cfg(test)]
mod tests {
    use super::hundredths;

    #[test]
    fn hundredths_are_written_as_a_two_place_decimal() {
        for (value, written) in [(0, "0.00"), (-5, "-0.05"), (125, "1.25"), (-100, "-1.00")] {
            assert_eq!(hundredths(value), written);
        }
    }
}
