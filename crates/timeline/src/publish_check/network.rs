//! Les réseaux visés, sous le nom de leur préréglage d'export (SV-445),
//! et ce que le conseil en suppose.
//!
//! **Approximations, jamais des limites officielles.** La plage de durée
//! est celle que les guides de 2026 citent le plus pour être poussé, pas
//! la durée qu'un réseau accepte (`networks.json` dit celle-là). Les
//! zones couvertes sont celles des gabarits qui circulent : la légende et
//! les boutons recouvrent le bas et le bord droit de l'image, le nom du
//! compte et les onglets le haut. Les réseaux les déplacent d'une version
//! de l'application à l'autre.

use super::zone::Area;

/// Un réseau visé.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum Network {
    /// `TikTok`, préréglage `tiktok`.
    TikTok,
    /// Instagram Reels, préréglage `reels`.
    Reels,
    /// `YouTube` Shorts, préréglage `shorts`.
    Shorts,
    /// Le carré d'un fil (Instagram, `LinkedIn`), préréglage
    /// `square_1080`.
    Square,
}

/// Les bords couverts par l'interface, en pour cent de l'image : haut,
/// bas, droite.
pub(super) struct Margins {
    pub(super) top: i64,
    pub(super) bottom: i64,
    pub(super) right: i64,
}

impl Network {
    /// Tous, dans l'ordre des préréglages.
    pub const ALL: [Self; 4] = [Self::TikTok, Self::Reels, Self::Shorts, Self::Square];

    /// Le réseau du préréglage `preset` ; `None` pour un préréglage qui ne
    /// vise aucun réseau.
    #[must_use]
    pub fn from_preset(preset: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|network| network.preset() == preset)
    }

    /// Le nom de son préréglage.
    #[must_use]
    pub const fn preset(self) -> &'static str {
        match self {
            Self::TikTok => "tiktok",
            Self::Reels => "reels",
            Self::Shorts => "shorts",
            Self::Square => "square_1080",
        }
    }

    /// Son nom, tel qu'un conseil l'écrit.
    #[must_use]
    pub const fn name(self) -> &'static str {
        match self {
            Self::TikTok => "TikTok",
            Self::Reels => "Reels",
            Self::Shorts => "Shorts",
            Self::Square => "le carré",
        }
    }

    /// Ce que l'interface laisse libre, en pour cent de l'image : tout le
    /// cadre moins les bords couverts ; le cadre entier pour le carré.
    #[must_use]
    pub const fn safe_area(self) -> Area {
        match self.margins() {
            Some(margins) => Area {
                x: 0,
                y: margins.top,
                w: 100 - margins.right,
                h: 100 - margins.top - margins.bottom,
            },
            None => Area {
                x: 0,
                y: 0,
                w: 100,
                h: 100,
            },
        }
    }

    /// La plage de durée usuelle, en secondes : voir l'en-tête.
    pub(super) const fn usual_seconds(self) -> (i64, i64) {
        match self {
            Self::TikTok | Self::Shorts | Self::Square => (15, 60),
            Self::Reels => (15, 90),
        }
    }

    /// Les bords couverts ; `None` pour le carré, qu'aucune interface ne
    /// recouvre dans un fil.
    pub(super) const fn margins(self) -> Option<Margins> {
        match self {
            Self::TikTok => Some(Margins {
                top: 10,
                bottom: 20,
                right: 15,
            }),
            Self::Reels => Some(Margins {
                top: 10,
                bottom: 20,
                right: 12,
            }),
            Self::Shorts => Some(Margins {
                top: 10,
                bottom: 25,
                right: 15,
            }),
            Self::Square => None,
        }
    }

    /// Les mots d'un nom de fichier qui trahissent ce réseau : un média
    /// téléchargé depuis lui porte souvent son filigrane.
    pub(super) const fn traces(self) -> &'static [&'static str] {
        match self {
            Self::TikTok => &["tiktok", "snaptik", "ssstik", "musicaldown"],
            Self::Reels => &["instagram", "snapinsta", "igram"],
            Self::Shorts => &["youtube", "shorts"],
            Self::Square => &[],
        }
    }
}
