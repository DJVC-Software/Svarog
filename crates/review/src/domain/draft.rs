//! Le projet neuf que l'accueil fait créer (SV-355) : son nom, son cadre
//! et sa cadence, parmi ceux que l'accueil propose.
//!
//! Quatre cadres, ceux des écrans où une vidéo se publie (SV-415), et
//! quatre cadences entières : un projet neuf ne se règle pas plus finement
//! depuis l'accueil. Toutes les dimensions sont paires, comme les veut
//! l'encodeur H.264 du rendu. Le temps reste rationnel jusqu'au fil, où la cadence part en
//! `"num/1"` (`client/create.rs`).

/// Ce que `project_new` reçoit d'un projet neuf, hors de son chemin, que
/// le modèle ne connaît pas (voir l'en-tête de `domain.rs`).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Draft {
    /// Le nom du projet, tel que son fichier le portera : celui de son
    /// fichier aussi (`choice.rs`).
    pub name: String,
    /// Son cadre.
    pub format: Format,
    /// Sa cadence.
    pub cadence: Cadence,
}

/// Le cadre d'un projet neuf.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Format {
    /// 16:9, 1920 × 1080 : la vidéo longue.
    #[default]
    Landscape,
    /// 9:16, 1080 × 1920 : l'extrait court, en hauteur.
    Portrait,
    /// 1:1, 1080 × 1080 : le carré.
    Square,
    /// 4:5, 1080 × 1350 : la publication d'un fil, un peu plus haute que
    /// large.
    Feed,
}

impl Format {
    /// Les quatre cadres, dans l'ordre où l'accueil les propose.
    pub const ALL: [Self; 4] = [Self::Landscape, Self::Portrait, Self::Square, Self::Feed];

    /// La largeur et la hauteur, en pixels.
    #[must_use]
    pub const fn size(self) -> (u32, u32) {
        match self {
            Self::Landscape => (1920, 1080),
            Self::Portrait => (1080, 1920),
            Self::Square => (1080, 1080),
            Self::Feed => (1080, 1350),
        }
    }

    /// Le rapport de la largeur à la hauteur, tel que l'accueil l'écrit.
    #[must_use]
    pub const fn ratio(self) -> &'static str {
        match self {
            Self::Landscape => "16:9",
            Self::Portrait => "9:16",
            Self::Square => "1:1",
            Self::Feed => "4:5",
        }
    }
}

/// La cadence d'un projet neuf, en images par seconde.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub enum Cadence {
    /// 24.
    Fps24,
    /// 25 : la cadence de la diffusion en Europe.
    #[default]
    Fps25,
    /// 30.
    Fps30,
    /// 60 : le mouvement fluide d'un écran capturé ou d'un jeu.
    Fps60,
}

impl Cadence {
    /// Les quatre cadences, dans l'ordre où l'accueil les propose.
    pub const ALL: [Self; 4] = [Self::Fps24, Self::Fps25, Self::Fps30, Self::Fps60];

    /// Le nombre d'images par seconde.
    #[must_use]
    pub const fn fps(self) -> u32 {
        match self {
            Self::Fps24 => 24,
            Self::Fps25 => 25,
            Self::Fps30 => 30,
            Self::Fps60 => 60,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Cadence, Format};

    /// La mutation qu'il tue : un cadre dont la largeur et la hauteur
    /// démentent le rapport que l'accueil écrit.
    #[test]
    fn each_format_has_the_size_its_ratio_says() {
        let expected = [
            ("16:9", 1920, 1080),
            ("9:16", 1080, 1920),
            ("1:1", 1080, 1080),
            ("4:5", 1080, 1350),
        ];
        let actual: Vec<_> = Format::ALL
            .iter()
            .map(|format| {
                let (width, height) = format.size();
                (format.ratio(), width, height)
            })
            .collect();
        assert_eq!(actual, expected);
    }

    #[test]
    fn sixty_frames_per_second_is_offered() {
        let offered: Vec<u32> = Cadence::ALL.iter().map(|cadence| cadence.fps()).collect();
        assert_eq!(offered, [24, 25, 30, 60]);
    }
}
