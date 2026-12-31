//! Des sous-titres « karaoké » (SV-424) : les mots montrés par petits
//! groupes, le mot prononcé surligné, l'entrée du groupe animée — comme
//! les sous-titres de `TikTok`, Reels ou Shorts.
//!
//! Des bornes que le domaine tient ([`Level`]) : un groupe de 1 à 5 mots,
//! un mot grossi de 100 à 200 %. Au-delà, un groupe ne tient plus sur une
//! ligne d'image verticale, et un mot grossi déborde de son groupe.

use serde::{Deserialize, Serialize};

use crate::color::Rgba;
use crate::level::Level;

/// Le nombre de mots d'un groupe.
pub type GroupSize = Level<1, 5>;

/// L'échelle du mot prononcé, en pour cent de celle des autres.
pub type WordScale = Level<100, 200>;

/// La largeur d'une ligne, en pour cent de celle de l'image (SV-477).
pub type LineWidth = Level<30, 100>;

/// Le surlignage mot à mot des sous-titres incrustés.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Karaoke {
    /// Les mots montrés ensemble, de 1 à 5.
    pub words_per_group: GroupSize,
    /// La couleur du mot prononcé.
    pub accent: Rgba,
    /// L'échelle du mot prononcé, de 100 à 200 % ; 100 ne le grossit pas.
    pub scale_percent: WordScale,
    /// L'entrée d'un groupe.
    pub entrance: Entrance,
    /// Les mots en majuscules, sans la ponctuation qui les borde ; absent
    /// d'un fichier d'avant, faux.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub uppercase: bool,
    /// Le mot prononcé part plus gros que son échelle et y retombe d'un
    /// saut bref ; absent d'un fichier d'avant, faux.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub word_pop: bool,
    /// La largeur au-delà de laquelle un groupe passe à la ligne, de 30 à
    /// 100 % de l'image (SV-477) ; absente, [`Karaoke::USUAL_WIDTH`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width_percent: Option<LineWidth>,
}

impl Karaoke {
    /// La largeur de ligne d'un karaoké qui n'en nomme pas : 80 % de
    /// l'image, la marge d'un téléphone tenu en main.
    pub const USUAL_WIDTH: i32 = 80;

    /// La largeur de ligne, en pour cent de l'image.
    #[must_use]
    pub fn line_width(&self) -> i32 {
        self.max_width_percent
            .map_or(Self::USUAL_WIDTH, LineWidth::value)
    }
}

/// L'entrée d'un groupe de mots à l'image.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum Entrance {
    /// Il apparaît d'un coup.
    Cut,
    /// Il apparaît en fondu.
    Fade,
    /// Il apparaît petit et grandit d'un saut.
    Pop,
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn a_karaoke_writes_its_fields_and_reads_them_back() -> TestResult {
        let karaoke = Karaoke {
            words_per_group: GroupSize::new(3)?,
            accent: Rgba {
                r: 0xff,
                g: 0xd4,
                b: 0,
                a: 0xff,
            },
            scale_percent: WordScale::new(115)?,
            entrance: Entrance::Pop,
            uppercase: true,
            word_pop: true,
            max_width_percent: Some(LineWidth::new(70)?),
        };
        let json = serde_json::to_string(&karaoke)?;
        assert_eq!(serde_json::from_str::<Karaoke>(&json)?, karaoke);
        Ok(())
    }

    #[test]
    fn a_karaoke_of_before_reads_without_capitals_nor_word_pop() -> TestResult {
        let json =
            r##"{"words_per_group":3,"accent":"#ffd400ff","scale_percent":100,"entrance":"Cut"}"##;
        let karaoke: Karaoke = serde_json::from_str(json)?;
        assert!(!karaoke.uppercase && !karaoke.word_pop);
        assert_eq!(karaoke.line_width(), Karaoke::USUAL_WIDTH);
        assert_eq!(serde_json::to_string(&karaoke)?, json);
        Ok(())
    }

    #[test]
    fn a_group_of_six_words_is_refused_on_read() {
        let json =
            r##"{"words_per_group":6,"accent":"#ffd400ff","scale_percent":100,"entrance":"Cut"}"##;
        assert!(serde_json::from_str::<Karaoke>(json).is_err());
    }
}
