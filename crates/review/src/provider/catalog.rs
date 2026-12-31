//! Les fournisseurs que Svarog connaît, tels que les cartes les montrent :
//! leur nom, leur pastille, ce qu'ils savent faire, et le compte de leur
//! clé dans le trousseau.
//!
//! **Une pastille et une initiale, jamais un logo** (docs/design/README.md
//! § 7) : la seule exception du guide est le logo d'un réseau, que Simple
//! Icons porte sous CC0 ; les marques des fournisseurs ne sont pas
//! redessinées. La couleur est celle de leur marque, éclaircie pour le
//! thème sombre comme celle des réseaux.

use egui::Color32;

use super::kind::Capability;

/// Un fournisseur connu.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Known {
    /// Anthropic, ses modèles Claude.
    Anthropic,
    /// `OpenAI`, ses modèles GPT.
    OpenAi,
    /// `ElevenLabs`.
    ElevenLabs,
    /// Piper, sur le poste.
    LocalVoice,
}

impl Known {
    /// Tous, dans l'ordre des cartes.
    pub const ALL: [Self; 4] = [
        Self::Anthropic,
        Self::OpenAi,
        Self::ElevenLabs,
        Self::LocalVoice,
    ];

    /// Son nom, et ce qu'on y appelle.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::Anthropic => "Anthropic (Claude)",
            Self::OpenAi => "OpenAI (GPT)",
            Self::ElevenLabs => "ElevenLabs",
            Self::LocalVoice => "Voix locale",
        }
    }

    /// Ce qu'il sait faire.
    #[must_use]
    pub const fn capabilities(self) -> &'static [Capability] {
        match self {
            Self::Anthropic => &[Capability::Text],
            Self::OpenAi => &[Capability::Text, Capability::Voice],
            Self::ElevenLabs => &[Capability::Voice, Capability::Effect, Capability::Music],
            Self::LocalVoice => &[Capability::Voice],
        }
    }

    /// Le nom de son compte dans le trousseau et dans le fichier des
    /// réglages ; aucun trousseau pour la voix locale, sans clé.
    #[must_use]
    pub const fn account(self) -> &'static str {
        match self {
            Self::Anthropic => "anthropic",
            Self::OpenAi => "openai",
            Self::ElevenLabs => "elevenlabs",
            Self::LocalVoice => "local",
        }
    }

    /// Vrai s'il demande une clé, et si un envoi part sur le réseau.
    #[must_use]
    pub const fn remote(self) -> bool {
        !matches!(self, Self::LocalVoice)
    }

    /// Sa pastille : l'initiale, et la couleur de la marque lisible sur
    /// les cartes.
    pub(crate) const fn badge(self) -> (char, Color32) {
        match self {
            Self::Anthropic => ('A', Color32::from_rgb(0xE0, 0x8A, 0x6C)),
            Self::OpenAi => ('O', Color32::from_rgb(0x3D, 0xC4, 0x9E)),
            Self::ElevenLabs => ('E', Color32::from_gray(200)),
            Self::LocalVoice => ('V', Color32::from_rgb(0x8C, 0xB4, 0xF0)),
        }
    }
}

/// La pastille d'un serveur MCP.
pub(crate) const MCP_BADGE: (char, Color32) = ('M', Color32::from_rgb(0xB8, 0x9C, 0xE8));
