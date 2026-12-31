//! Les préréglages des réseaux verticaux (SV-445) : `TikTok`, Instagram
//! Reels, `YouTube` Shorts, et le carré. Ce qu'ils valent en encodage, et
//! le cadre qu'ils exigent du projet.
//!
//! **Un débit, pas un CRF.** Les trois réseaux réencodent ce qu'ils
//! reçoivent, comme `YouTube`, mais ils bornent l'envoi : Instagram veut
//! 25 Mbit/s au plus et 300 Mo, et la taille d'un fichier à débit moyen se
//! prévoit avant le rendu (débit × durée), ce qu'un CRF ne permet pas. Dix
//! mégabits suffisent au 1080 × 1920 d'un téléphone sans perte visible à
//! la lecture, et laissent trois minutes sous 300 Mo.
//!
//! **La cadence est celle du projet.** Les trois réseaux acceptent de 23 à
//! 60 images par seconde : forcer 30 i/s doublerait une image sur quatre
//! d'un épisode à 24 i/s, et ce saut se voit dans un mouvement lent.
//!
//! **Le cadre est exigé, jamais forcé** : un projet d'un autre format est
//! refusé, ou mis en bandes si la demande le dit
//! ([`Fit`](crate::Fit)) ; l'image n'est jamais étirée.

use std::num::NonZeroU32;

use svarog_timeline::Master;

use crate::domain::{AudioCodec, Container, Encoding, OutputPreset, RateControl, VideoCodec};

/// 10 000 kbit/s de vidéo : voir l'en-tête.
const VIDEO_10M: NonZeroU32 = match NonZeroU32::new(10_000) {
    Some(kbps) => kbps,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// 128 kbit/s AAC : ce qu'Instagram demande pour un reel, et ce que les
/// trois réseaux redistribuent au plus.
const AAC_128: NonZeroU32 = match NonZeroU32::new(128) {
    Some(kbps) => kbps,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// H.264 à 10 Mbit/s, AAC 128 kbit/s, MP4 avec l'index en tête : l'atome
/// `moov` devant, qu'Instagram exige.
pub(super) const SOCIAL: Encoding = match Encoding::new(
    VideoCodec::H264(RateControl::BitrateKbps(VIDEO_10M)),
    AudioCodec::Aac { kbps: AAC_128 },
    Container::Mp4,
) {
    Ok(encoding) => encoding,
    // Évalué à la compilation : une paire refusée ici refuse le build.
    Err(_) => unreachable!(),
};

/// Le master que les réseaux proposent (SV-475) : −14 LUFS, la sonie à
/// laquelle les trois renormalisent, et −1 dBTP, la marge qu'un réencodage
/// AAC dépasse sans saturer.
const NETWORK_MASTER: Master = match Master::new(Some(-140), Some(-10)) {
    Ok(master) => master,
    // Évalué à la compilation : un master refusé ici refuse le build.
    Err(_) => unreachable!(),
};

/// Le cadre vertical des trois réseaux.
const PORTRAIT: (u32, u32) = (1080, 1920);

/// Le carré.
const SQUARE: (u32, u32) = (1080, 1080);

impl OutputPreset {
    /// Le cadre que la forme exige du projet, en pixels (largeur,
    /// hauteur) ; `None` quand elle encode le cadre du projet tel qu'il
    /// est, comme les formes `YouTube` et `ProRes`.
    #[must_use]
    pub const fn frame(&self) -> Option<(u32, u32)> {
        match self {
            Self::TikTok | Self::Reels | Self::Shorts => Some(PORTRAIT),
            Self::Square1080 => Some(SQUARE),
            Self::YouTube1080p | Self::YouTube2160p | Self::ProResProxy | Self::Custom(_) => None,
        }
    }

    /// Le master que la forme propose au projet qui n'en a pas ; `None`
    /// pour une forme qui ne vise pas un réseau.
    #[must_use]
    pub const fn proposed_master(&self) -> Option<Master> {
        match self {
            Self::TikTok | Self::Reels | Self::Shorts | Self::Square1080 => Some(NETWORK_MASTER),
            Self::YouTube1080p | Self::YouTube2160p | Self::ProResProxy | Self::Custom(_) => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    fn line(preset: &OutputPreset) -> String {
        preset
            .args()
            .iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect::<Vec<_>>()
            .join(" ")
    }

    #[test]
    fn the_social_presets_share_one_encoding_that_is_the_snapshot() {
        insta::assert_snapshot!("social", line(&OutputPreset::TikTok));
        for preset in [
            OutputPreset::Reels,
            OutputPreset::Shorts,
            OutputPreset::Square1080,
        ] {
            assert_eq!(line(&preset), line(&OutputPreset::TikTok), "{preset:?}");
        }
    }

    #[test]
    fn the_social_encoding_holds_the_values_of_the_ticket() -> Result<(), Box<dyn StdError>> {
        let encoding = OutputPreset::Reels.encoding();
        let kbps = |value| NonZeroU32::new(value).ok_or("débit nul");
        assert_eq!(
            encoding.video(),
            VideoCodec::H264(RateControl::BitrateKbps(kbps(10_000)?))
        );
        assert_eq!(encoding.audio(), AudioCodec::Aac { kbps: kbps(128)? });
        assert_eq!(encoding.container(), Container::Mp4);
        Ok(())
    }

    #[test]
    fn the_vertical_presets_demand_1080_by_1920_and_the_square_1080_by_1080() {
        for preset in [
            OutputPreset::TikTok,
            OutputPreset::Reels,
            OutputPreset::Shorts,
        ] {
            assert_eq!(preset.frame(), Some((1080, 1920)), "{preset:?}");
        }
        assert_eq!(OutputPreset::Square1080.frame(), Some((1080, 1080)));
        assert_eq!(
            OutputPreset::YouTube2160p.frame(),
            None,
            "les formes d'avant encodent le cadre du projet"
        );
    }
}
