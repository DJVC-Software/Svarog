//! Ce que la fenêtre équilibre du son (SV-414) : une piste qui baisse
//! sous une autre, et un clip amené à une sonie cible.
//!
//! **Normaliser mesure, puis règle le volume.** La sonie se lit sur la
//! source du clip (`media_analyze` op `loudness`), avant tout réglage : le
//! volume qui amène le clip à la cible ne dépend donc pas de celui qu'il a.
//! Celui de sa piste s'y multiplie encore, comme partout ailleurs.

use super::clip::open_clip;
use super::{Edit, Op, lane};
use crate::domain::scene::{Ducking, ItemId, Scene, TrackId};

/// Les sonies que « Normaliser » propose, en LUFS, la première par
/// défaut : −14 pour les réseaux (`TikTok`, Instagram, `YouTube`), −16 pour
/// la voix, −23 pour la diffusion (EBU R128).
pub const TARGETS: [i32; 3] = [-14, -16, -23];

/// Le plus fort volume d'un clip, en pour cent, celui du domaine.
const LOUDEST: f64 = 400.0;

impl Edit {
    /// La piste `track` qui baisse sous `duck`, ou plus du tout ; `None`
    /// si la scène ne la porte pas, si elle l'a déjà, ou si elle baisserait
    /// sous elle-même — le serveur le refuserait.
    #[must_use]
    pub fn duck(scene: &Scene, track: &TrackId, duck: Option<Ducking>) -> Option<Self> {
        let held = lane(scene, track)?;
        let itself = duck.as_ref().is_some_and(|duck| duck.under == *track);
        if held.duck == duck || itself {
            return None;
        }
        let track = track.clone();
        Some(Self {
            op: Op::Duck { track, duck },
            guard: Vec::new(),
        })
    }

    /// Le clip `clip` amené à la sonie `target`, en LUFS ; `None` si la
    /// scène ne le porte pas sur une piste ouverte, ou s'il ne dit pas son
    /// média et sa source.
    #[must_use]
    pub fn normalize(scene: &Scene, clip: &ItemId, target: i32) -> Option<Self> {
        let block = open_clip(scene, clip)?;
        let (media, source) = (block.media.clone()?, block.source?);
        Some(Self {
            op: Op::Normalize {
                clip: clip.clone(),
                media,
                source,
                target,
            },
            guard: Vec::new(),
        })
    }
}

/// Le volume, en pour cent, qui amène un son de sonie `integrated` (en
/// dixièmes de LUFS) à `target` LUFS, et s'il a fallu l'arrêter à 400 %.
///
/// Un gain de `target − integrated` décibels : `100 × 10^(gain / 20)`.
/// Un silence (−70 LUFS) demanderait des milliers de pour cent : il
/// s'arrête à 400 %, et le dit.
#[must_use]
pub fn loud_volume(integrated: i32, target: i32) -> (u16, bool) {
    let gain = f64::from(target) - f64::from(integrated) / 10.0;
    let wanted = 100.0 * 10_f64.powf(gain / 20.0);
    let capped = wanted > LOUDEST;
    // Borné à 0..=400 puis arrondi : la conversion ne tronque rien.
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "borné à 0..=400 juste avant"
    )]
    let percent = wanted.clamp(0.0, LOUDEST).round() as u16;
    (percent, capped)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_sound_six_decibels_too_quiet_doubles_its_volume() {
        assert_eq!(loud_volume(-200, -14), (200, false));
    }

    #[test]
    fn a_sound_at_the_target_keeps_its_volume_and_a_loud_one_goes_down() {
        assert_eq!(loud_volume(-140, -14), (100, false));
        assert_eq!(loud_volume(-80, -14), (50, false));
    }

    #[test]
    fn a_silence_stops_at_four_hundred_percent_and_says_so() {
        assert_eq!(loud_volume(-700, -14), (400, true));
    }
}
