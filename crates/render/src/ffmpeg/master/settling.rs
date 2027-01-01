//! La suite des essais du master (SV-519) : d'un essai mesuré, l'étage du
//! suivant ; les essais épuisés, l'étage gardé, toujours un étage essayé.
//!
//! **Ce que l'essai corrige, c'est l'encodeur.** Mesuré sur le mix de
//! `montage whole`, le limiteur tient son plafond à 0,1 dB près à 192 kHz
//! comme après le retour à 48 kHz, sous ffmpeg 8.0.1 comme sous 9.0.3. La
//! crête qui dépasse naît à l'encodage AAC, sur une attaque brusque
//! (4,02 s) : jusqu'à +1,9 dB au-dessus du plafond sous ffmpeg 8.0.1, et
//! jusqu'à +1,3 dB sous 9.0.3. Ce dépassement ne suit pas le plafond : à
//! −2,3 dB il fait +1,2 dB, à −2,7 +1,8 dB, à −3,0 +2,3 dB, puis à −3,3 de
//! nouveau +1,5 dB. Descendre le plafond de l'excès mesuré ne suffit donc
//! pas toujours, et l'essai suivant doit être mesuré lui aussi.
//!
//! **Le défaut corrigé** : après le dernier essai, l'étage corrigé partait
//! au rendu sans avoir été essayé. Sous ffmpeg 8.0.1, le quatrième essai
//! (gain +6,00 dB, plafond −2,30) dépassait de 0,3 dB, et l'export partait
//! à +6,40 dB et −2,70, jamais essayés, pour une crête de −0,9 dBTP.
//! L'étage gardé est maintenant toujours un étage essayé : celui qui tient
//! les deux, sinon celui qui tient le plafond au plus près de la cible,
//! sinon celui qui dépasse le moins.

use crate::graph::Stage;

use super::MOST;

/// L'écart à la cible qu'un essai laisse, en centièmes de dB.
const CLOSE: i32 = 20;
/// Ce que le plafond descend en plus de l'excès mesuré, en centièmes. La
/// valeur est mesurée : sur ce mix, deux essais voisins font varier le
/// dépassement de l'AAC de 0,4 dB. Avec 0,1 dB de marge, ffmpeg 8.0.1 tenait
/// au septième essai et 9.0.3 au cinquième ; avec 0,5 dB, au sixième et au
/// quatrième.
const MARGIN: i32 = 50;

/// Les essais faits, et l'étage du prochain.
#[derive(Debug)]
pub(super) struct Settling {
    /// L'étage à essayer.
    pub(super) next: Stage,
    /// Le plafond, en centièmes de dBTP.
    ceiling: i32,
    /// L'essai qui tient le plafond au plus près de la cible, et son
    /// écart.
    held: Option<(Stage, i32)>,
    /// L'essai qui dépasse le moins, et son excès.
    least: Option<(Stage, i32)>,
}

impl Settling {
    /// Les essais à partir de `first`, sous `ceiling` centièmes de dBTP.
    pub(super) const fn new(first: Stage, ceiling: i32) -> Self {
        Self {
            next: first,
            ceiling,
            held: None,
            least: None,
        }
    }

    /// L'essai de [`Settling::next`] mesuré : `short` centièmes de dB sous
    /// la cible et une crête de `peak` dixièmes de dBTP. Rend l'étage s'il
    /// tient la cible et le plafond ; sinon prépare le suivant.
    pub(super) fn tried(&mut self, short: i32, peak: Option<i32>) -> Option<Stage> {
        let tried = self.next;
        let over = peak.map_or(0, |peak| (peak * 10 - self.ceiling).max(0));
        if over == 0 && short.abs() <= CLOSE {
            return Some(tried);
        }
        if over == 0 {
            if self.held.is_none_or(|(_, gap)| short.abs() < gap) {
                self.held = Some((tried, short.abs()));
            }
        } else if self.least.is_none_or(|(_, excess)| over < excess) {
            self.least = Some((tried, over));
        }
        self.next.gain = (tried.gain + short).clamp(-MOST, MOST);
        if over > 0 {
            self.next.ceiling = tried.ceiling.map(|limit| limit - over - MARGIN);
        }
        None
    }

    /// Les essais épuisés : l'étage essayé qui tient le plafond au plus
    /// près de la cible, sinon celui qui dépasse le moins.
    pub(super) fn settled(self) -> Stage {
        self.held
            .or(self.least)
            .map_or(self.next, |(stage, _)| stage)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const fn stage(gain: i32, ceiling: i32) -> Stage {
        Stage {
            gain,
            ceiling: Some(ceiling),
        }
    }

    /// Ce que mesure l'export du mix de `montage whole` sous ffmpeg 8.0.1
    /// (AAC 128k), par étage : sonie intégrée et crête vraie, en dixièmes.
    /// Mesures du poste ; l'export rend à l'étage la mesure de son essai.
    const FFMPEG_8: [((i32, i32), (i32, i32)); 6] = [
        ((430, -100), (-145, -5)),
        ((480, -200), (-146, -11)),
        ((540, -200), (-146, -8)),
        ((600, -270), (-145, -9)),
        ((650, -330), (-145, -18)),
        ((700, -330), (-139, -19)),
    ];

    /// La mesure de `stage` sous ffmpeg 8.0.1, en écart à −14 LUFS et en
    /// crête.
    fn measured(stage: Stage) -> Option<(i32, Option<i32>)> {
        let ceiling = stage.ceiling?;
        let (_, (lufs, peak)) = FFMPEG_8
            .iter()
            .find(|(key, _)| *key == (stage.gain, ceiling))?;
        Some(((-140 - lufs) * 10, Some(*peak)))
    }

    /// LE CRITÈRE : sous ffmpeg 8.0.1, les essais aboutissent à un étage
    /// essayé qui tient −1 dBTP et −14 LUFS à 0,2 dB près.
    #[test]
    fn under_ffmpeg_8_the_trials_end_on_a_tried_stage_under_the_ceiling() {
        let mut settling = Settling::new(stage(430, -100), -100);
        let mut kept = None;
        for _ in 0..FFMPEG_8.len() {
            let Some((short, peak)) = measured(settling.next) else {
                break;
            };
            kept = settling.tried(short, peak);
            if kept.is_some() {
                break;
            }
        }
        assert_eq!(kept, Some(stage(700, -330)));
    }

    /// La mutation qu'elle tue : l'étage corrigé après le dernier essai,
    /// rendu sans avoir été essayé (le −0,9 dBTP de SV-519).
    #[test]
    fn out_of_trials_the_stage_kept_is_the_tried_one_under_the_ceiling() {
        let mut settling = Settling::new(stage(430, -100), -100);
        assert_eq!(settling.tried(50, Some(-5)), None);
        assert_eq!(settling.tried(60, Some(-11)), None);
        assert_eq!(settling.tried(60, Some(-8)), None);
        assert_eq!(settling.next, stage(600, -270), "jamais essayé");
        assert_eq!(settling.settled(), stage(480, -200));
    }

    #[test]
    fn with_no_trial_under_the_ceiling_the_least_excess_is_kept() {
        let mut settling = Settling::new(stage(430, -100), -100);
        assert_eq!(settling.tried(50, Some(-5)), None);
        assert_eq!(settling.tried(40, Some(-8)), None);
        assert_eq!(settling.settled(), stage(480, -200));
    }

    #[test]
    fn a_trial_on_target_and_under_the_ceiling_is_kept_at_once() {
        let mut settling = Settling::new(stage(430, -100), -100);
        assert_eq!(settling.tried(-10, Some(-12)), Some(stage(430, -100)));
        assert_eq!(settling.tried(0, None), Some(stage(430, -100)));
    }
}
