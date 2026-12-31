//! Le surlignage mot à mot d'un sous-titre incrusté (SV-424), dans les
//! mots de `subtitles_set` : lu sous `style.karaoke`, relu tel quel par
//! `subtitles_get`.

use rmcp::schemars::{self, JsonSchema};
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};
use svarog_timeline::{Entrance, Karaoke, Level, Rgba};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};

/// Des groupes de mots, le mot prononcé surligné, l'entrée animée.
#[derive(Debug, Clone, Deserialize, JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct KaraokeParams {
    /// Les mots montrés ensemble, de 1 à 5 : 3 pour des sous-titres de
    /// vidéo verticale.
    #[schemars(range(min = 1, max = 5))]
    words_per_group: i32,
    /// La couleur du mot prononcé, `"#rrggbbaa"` : `"#ffd400ff"` est un
    /// jaune opaque.
    accent: String,
    /// L'échelle du mot prononcé, de 100 à 200 % ; `100` par défaut, qui
    /// ne le grossit pas.
    #[serde(default = "full")]
    #[schemars(range(min = 100, max = 200))]
    scale_percent: i32,
    /// L'entrée d'un groupe ; `none` par défaut.
    #[serde(default)]
    entrance: EntranceParams,
    /// Les mots en majuscules, sans la ponctuation qui les borde ; `false`
    /// par défaut. La ponctuation coupe encore les groupes.
    #[serde(default)]
    uppercase: bool,
    /// Le mot prononcé part 15 % plus gros que son échelle et y retombe en
    /// 90 ms ; `false` par défaut.
    #[serde(default)]
    word_pop: bool,
    /// La largeur au-delà de laquelle un groupe passe à la ligne, de 30 à
    /// 100 % de l'image ; `80` par défaut. La coupure est équilibrée :
    /// aucun mot seul sur une ligne quand on peut l'éviter.
    #[serde(default)]
    #[schemars(range(min = 30, max = 100))]
    max_width_percent: Option<i32>,
}

/// L'entrée d'un groupe de mots à l'image.
#[derive(Debug, Clone, Copy, Default, Deserialize, Serialize, JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(super) enum EntranceParams {
    /// Il apparaît d'un coup.
    #[default]
    None,
    /// Il apparaît en fondu.
    Fade,
    /// Il apparaît petit et grandit d'un saut.
    Pop,
}

const fn full() -> i32 {
    100
}

impl KaraokeParams {
    /// Le surlignage du domaine.
    ///
    /// # Errors
    ///
    /// `invalid_params` hors bornes ou sur une couleur mal écrite, nommant
    /// le champ.
    pub(super) fn karaoke(&self) -> Result<Karaoke, ToolError> {
        let refused = |message: String, parameter: &str| {
            tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": parameter }))
        };
        let words = "style.karaoke.words_per_group";
        let scale = "style.karaoke.scale_percent";
        let accent = "style.karaoke.accent";
        let width = "style.karaoke.max_width_percent";
        Ok(Karaoke {
            words_per_group: Level::new(self.words_per_group)
                .map_err(|refusal| refused(format!("{words} : {refusal}"), words))?,
            accent: self
                .accent
                .parse::<Rgba>()
                .map_err(|refusal| refused(format!("{accent} : {refusal}"), accent))?,
            scale_percent: Level::new(self.scale_percent)
                .map_err(|refusal| refused(format!("{scale} : {refusal}"), scale))?,
            entrance: match self.entrance {
                EntranceParams::None => Entrance::Cut,
                EntranceParams::Fade => Entrance::Fade,
                EntranceParams::Pop => Entrance::Pop,
            },
            uppercase: self.uppercase,
            word_pop: self.word_pop,
            max_width_percent: self
                .max_width_percent
                .map(Level::new)
                .transpose()
                .map_err(|refusal| refused(format!("{width} : {refusal}"), width))?,
        })
    }
}

/// `karaoke` comme l'agent l'écrirait.
pub(super) fn written(karaoke: &Karaoke) -> Value {
    let entrance = match karaoke.entrance {
        Entrance::Cut => "none",
        Entrance::Fade => "fade",
        Entrance::Pop => "pop",
    };
    json!({
        "words_per_group": karaoke.words_per_group.value(),
        "accent": karaoke.accent.to_string(),
        "scale_percent": karaoke.scale_percent.value(),
        "entrance": entrance,
        "uppercase": karaoke.uppercase,
        "word_pop": karaoke.word_pop,
        "max_width_percent": karaoke.line_width(),
    })
}
