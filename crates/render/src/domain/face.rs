//! Ce que le rendu des textes sait d'une police (SV-478) : ses mesures en
//! unités de dessin, et ce qu'on en tire — le corps à écrire pour libass,
//! le plafond du contour, la largeur d'un mot.
//!
//! **Le corps demandé est la hauteur du cadratin en pixels du cadre**,
//! comme `drawtext` le lit (`fontsize`) et comme une référence dessinée par
//! une bibliothèque d'image le lit. libass, lui, donne au corps la hauteur
//! `usWinAscent + usWinDescent` de la police (le comportement de GDI) :
//! mesuré sur ffmpeg 9 et Montserrat Black, un `Fontsize` de 100 dessine
//! des capitales de 45 pixels quand `drawtext` en dessine 70. Le script ASS
//! écrit donc le corps multiplié par cette hauteur sur le cadratin
//! ([`FaceMetrics::ass_size`]).
//!
//! Du code pur : les mesures sont lues dans le fichier par l'adaptateur
//! (`fonts/metrics.rs`).

use std::collections::BTreeMap;

/// Les mesures d'une police, en unités de dessin.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct FaceMetrics {
    /// Le cadratin.
    pub units_per_em: u16,
    /// La hauteur que libass donne au corps : `usWinAscent +
    /// usWinDescent`, à défaut les hauteurs typographiques.
    pub line_units: u32,
    /// La graisse déclarée (`usWeightClass`) : 400 normal, 900 noir.
    pub weight: u16,
    /// L'avance de chaque caractère mesuré ; un caractère absent compte
    /// pour un demi-cadratin.
    pub advances: BTreeMap<char, u16>,
}

impl FaceMetrics {
    /// Le `Fontsize` qui donne à libass un cadratin de `size` pixels ;
    /// `size` tel quel sans mesure.
    #[must_use]
    pub fn ass_size(&self, size: u32) -> u32 {
        if self.units_per_em == 0 || self.line_units == 0 {
            return size;
        }
        let scaled = u64::from(size) * u64::from(self.line_units);
        let em = u64::from(self.units_per_em);
        u32::try_from((scaled + em / 2) / em).unwrap_or(size)
    }

    /// La largeur de `text` au corps de `size` pixels, sans crénage.
    #[must_use]
    pub fn width(&self, text: &str, size: u32) -> u32 {
        let em = u64::from(self.units_per_em.max(1));
        let half = self.units_per_em / 2;
        let units: u64 = text
            .chars()
            .map(|glyph| u64::from(*self.advances.get(&glyph).unwrap_or(&half)))
            .sum();
        u32::try_from(units * u64::from(size) / em).unwrap_or(u32::MAX)
    }
}

/// Vrai pour une famille déjà à la graisse maximale : son nom dit `Black`
/// ou `Heavy` (`ExtraBold`, `UltraBold` compris), ou sa graisse déclarée
/// vaut au moins 800. Le gras y est ignoré : le simuler épaissirait les
/// traits jusqu'à boucher les creux (SV-478).
#[must_use]
pub fn heavy(family: &str, weight: Option<u16>) -> bool {
    let name = family.to_lowercase().replace([' ', '-'], "");
    let named = ["black", "heavy", "extrabold", "ultrabold"]
        .iter()
        .any(|word| name.contains(word));
    named || weight.is_some_and(|weight| weight >= 800)
}

/// L'épaisseur de contour au-delà de laquelle les creux d'une police se
/// bouchent, au corps de `size` pixels : un vingt-quatrième du corps sur
/// une famille très grasse, mesuré sur « STEP 8 » en Montserrat Black
/// (`tests/text_beauty.rs`) ; un dixième ailleurs, où les creux sont
/// larges. Jamais moins d'un pixel.
#[must_use]
pub fn outline_cap(size: u32, heavy: bool) -> u32 {
    let divisor = if heavy { 24 } else { 10 };
    (size / divisor).max(1)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Des mesures de police grasse : cadratin de 1000, `usWinAscent +
    /// usWinDescent` de 1379.
    fn montserrat() -> FaceMetrics {
        FaceMetrics {
            units_per_em: 1000,
            line_units: 1379,
            weight: 900,
            advances: [('A', 700), (' ', 250)].into_iter().collect(),
        }
    }

    #[test]
    fn the_ass_size_gives_libass_an_em_of_the_asked_size() {
        assert_eq!(montserrat().ass_size(100), 138);
        assert_eq!(FaceMetrics::default().ass_size(100), 100);
    }

    #[test]
    fn a_width_adds_the_advances_and_counts_an_unknown_glyph_half_an_em() {
        let face = montserrat();
        assert_eq!(face.width("A A", 100), 165);
        assert_eq!(face.width("Ж", 100), 50);
    }

    #[test]
    fn a_black_or_heavy_family_or_a_weight_of_800_is_heavy() {
        assert!(heavy("Montserrat Black", None));
        assert!(heavy("Roboto Heavy", None));
        assert!(heavy("Inter ExtraBold", None));
        assert!(heavy("Inter", Some(800)));
        assert!(!heavy("DejaVu Sans", Some(400)));
    }

    #[test]
    fn the_outline_cap_is_tighter_on_a_heavy_face() {
        assert_eq!(outline_cap(96, true), 4);
        assert_eq!(outline_cap(96, false), 9);
        assert_eq!(outline_cap(10, true), 1);
    }
}
