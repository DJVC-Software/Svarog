//! Ce que chaque modèle pose : couleurs, et chaque épaisseur en diviseur
//! du corps.
//!
//! **Le contour par défaut vaut un quinzième du corps** (SV-478), là où
//! la référence des épisodes le met ; le rendu le plafonne encore sur une
//! police très grasse, pour que les creux des lettres restent ouverts
//! (`svarog-render`, `outline_cap`). **L'ombre est douce** : un décalage
//! court, une opacité partielle et un flou ; l'ombre franche reste à qui la
//! nomme.

use super::TextPreset;
use crate::color::Rgba;

pub(super) const WHITE: Rgba = rgba(0xff, 0xff, 0xff, 0xff);
pub(super) const BLACK: Rgba = rgba(0, 0, 0, 0xff);
/// Le noir presque pur du texte posé sur un fond clair.
pub(super) const INK: Rgba = rgba(0x11, 0x11, 0x11, 0xff);
/// Le jaune des étiquettes des épisodes.
pub(super) const YELLOW: Rgba = rgba(0xff, 0xd4, 0, 0xff);

pub(super) const fn rgba(r: u8, g: u8, b: u8, a: u8) -> Rgba {
    Rgba { r, g, b, a }
}

/// Ce qu'un modèle pose. Une ombre est sa couleur, puis les diviseurs de
/// son décalage et de son flou (`0` : franche).
#[derive(Clone, Copy)]
pub(super) struct Recipe {
    pub(super) color: Rgba,
    pub(super) outline: Option<(Rgba, u16)>,
    pub(super) background: Option<Rgba>,
    pub(super) shadow: Option<(Rgba, u16, u16)>,
    pub(super) bold: bool,
    pub(super) radius: Option<u16>,
    pub(super) box_outline: Option<(Rgba, u16)>,
}

/// Blanc, et rien d'autre : ce que chaque modèle complète.
const PLAIN: Recipe = Recipe {
    color: WHITE,
    outline: None,
    background: None,
    shadow: None,
    bold: false,
    radius: None,
    box_outline: None,
};

/// L'ombre douce des titres contourés : noir à 60 %, décalée d'un
/// vingtième du corps, floue d'un seizième.
const SOFT: (Rgba, u16, u16) = (rgba(0, 0, 0, 0x99), 20, 16);

/// Blanc, gras, contour noir d'un quinzième du corps, ombre douce.
const OUTLINED: Recipe = Recipe {
    outline: Some((BLACK, 15)),
    shadow: Some(SOFT),
    bold: true,
    ..PLAIN
};

/// Contour cyan, ombre magenta floue.
const NEON: Recipe = Recipe {
    outline: Some((rgba(0, 0xe5, 0xff, 0xff), 12)),
    shadow: Some((rgba(0xff, 0x2b, 0xd6, 0xcc), 20, 12)),
    ..PLAIN
};

/// Fond noir translucide.
const CLASSIC: Recipe = Recipe {
    background: Some(rgba(0, 0, 0, 0xb3)),
    ..PLAIN
};

/// Jaune, gras, contour noir, ombre douce plus sombre.
const YOUTUBE: Recipe = Recipe {
    color: rgba(0xff, 0xe1, 0x4d, 0xff),
    outline: Some((BLACK, 15)),
    shadow: Some((rgba(0, 0, 0, 0xcc), 14, 16)),
    bold: true,
    ..PLAIN
};

/// Une ombre légère, rien d'autre.
const MINIMAL: Recipe = Recipe {
    shadow: Some((rgba(0, 0, 0, 0x66), 32, 16)),
    ..PLAIN
};

/// L'étiquette jaune bordée de noir.
const BADGE: Recipe = Recipe {
    color: INK,
    background: Some(YELLOW),
    radius: Some(5),
    box_outline: Some((BLACK, 24)),
    ..PLAIN
};

/// Un rayon du corps entier : le rendu le ramène à la moitié de la
/// hauteur du fond, ce qui arrondit les deux bouts.
const PILL: Recipe = Recipe {
    color: INK,
    background: Some(WHITE),
    radius: Some(1),
    ..PLAIN
};

impl TextPreset {
    /// Ce que le modèle pose.
    pub(super) const fn recipe(self) -> Recipe {
        match self {
            Self::Tiktok | Self::Episode => OUTLINED,
            Self::Neon => NEON,
            Self::ClassicSubtitle => CLASSIC,
            Self::YoutubeTitle => YOUTUBE,
            Self::Minimal => MINIMAL,
            Self::Badge => BADGE,
            Self::Pill => PILL,
        }
    }
}

/// `size / ratio`, au moins un pixel.
pub(super) fn part(size: u16, ratio: u16) -> u16 {
    (size / ratio.max(1)).max(1)
}
