//! Un paramètre d'effet d'extension : son nom, son titre, sa nature et
//! ses bornes, tels que le manifeste les écrit, jugés au chargement.
//!
//! **Un nombre est un entier**, borné, avec une échelle : `scale = 100`
//! écrit `40` en `0.40` dans le filtre. Le domaine ne porte aucun
//! flottant, et l'inspecteur glisse des pas entiers (docs/design § 9).
//!
//! **Ce qu'un booléen ou un choix écrit dans le filtre** est un texte
//! fixe du manifeste, jugé comme un gabarit (`template.rs`) : la valeur
//! que l'utilisateur donne choisit parmi eux, elle n'est jamais écrite.

use serde::Deserialize;
use svarog_timeline::{EffectToken, Rgb};

use super::template::{TemplateError, fixed};

/// Le plus long titre ou libellé admis.
const TITLE_MAX: usize = 80;
/// La plus longue unité admise.
const UNIT_MAX: usize = 12;
/// Le plus de choix admis pour un paramètre.
const CHOICES_MAX: usize = 12;
/// Les échelles admises.
const SCALES: [u32; 4] = [1, 10, 100, 1000];

/// Un paramètre jugé.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(try_from = "Written")]
pub struct Param {
    /// Son nom, l'emplacement `{nom}` des gabarits.
    pub name: EffectToken,
    /// Son libellé dans l'inspecteur.
    pub title: String,
    /// Son unité, affichée après la valeur ; vide sans unité.
    pub unit: String,
    /// Sa nature, ses bornes, son défaut.
    pub shape: Shape,
}

/// La nature d'un paramètre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Shape {
    /// Un entier de `min` à `max`, écrit divisé par `scale`.
    Number {
        /// Le plus petit.
        min: i32,
        /// Le plus grand.
        max: i32,
        /// La valeur de départ.
        default: i32,
        /// 1, 10, 100 ou 1000.
        scale: u32,
    },
    /// Un booléen, qui écrit `on` ou `off`.
    Switch {
        /// La valeur de départ.
        default: bool,
        /// Le texte écrit allumé.
        on: String,
        /// Le texte écrit éteint.
        off: String,
    },
    /// Une couleur, écrite `0xrrggbb`.
    Color {
        /// La valeur de départ.
        default: Rgb,
    },
    /// Un choix parmi `options`.
    Choice {
        /// L'identifiant de départ.
        default: EffectToken,
        /// Les choix, dans l'ordre de la liste.
        options: Vec<Choice>,
    },
}

/// Un choix d'un paramètre.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Choice {
    /// Ce que le projet garde.
    pub id: EffectToken,
    /// Ce que la liste montre.
    pub title: String,
    /// Ce que le filtre reçoit.
    pub value: String,
}

/// Pourquoi un paramètre est refusé.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParamError {
    /// Un titre, un libellé ou une unité vide ou trop long.
    #[error("paramètre « {0} » : titre ou unité vide ou trop long")]
    Title(String),
    /// Des bornes à l'envers, un défaut hors bornes, une échelle inconnue.
    #[error("paramètre « {0} » : min ≤ défaut ≤ max, et une échelle de 1, 10, 100 ou 1000")]
    Bounds(String),
    /// Des choix absents, en double, trop nombreux, ou un défaut absent.
    #[error("paramètre « {0} » : de 1 à 12 choix distincts, le défaut parmi eux")]
    Choices(String),
    /// Ce qu'écrit un booléen ou un choix n'est pas un texte admis.
    #[error("paramètre « {name} » : {source}")]
    Written {
        /// Le paramètre.
        name: String,
        /// Le refus du texte.
        source: TemplateError,
    },
}

/// Ce que le manifeste écrit d'un paramètre : tous les champs de toutes
/// les natures, chacun facultatif, que `judged` trie selon `type`. Une
/// énumération étiquetée aplatie (`flatten`) perdrait `deny_unknown_fields`.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    name: EffectToken,
    title: String,
    #[serde(default)]
    unit: String,
    #[serde(rename = "type")]
    nature: Nature,
    default: Option<Given>,
    min: Option<i32>,
    max: Option<i32>,
    scale: Option<u32>,
    on: Option<String>,
    off: Option<String>,
    options: Option<Vec<Choice>>,
}

/// La nature, par `type`.
#[derive(Clone, Copy, Deserialize)]
#[serde(rename_all = "lowercase")]
enum Nature {
    Number,
    Switch,
    Color,
    Choice,
}

/// Un défaut, de l'une des formes qu'un manifeste écrit.
#[derive(Deserialize)]
#[serde(untagged)]
enum Given {
    Number(i32),
    Switch(bool),
    Text(String),
}

impl TryFrom<Written> for Param {
    type Error = ParamError;

    fn try_from(written: Written) -> Result<Self, ParamError> {
        let name = written.name.to_string();
        let titled = |text: &str, max| !text.trim().is_empty() && text.chars().count() <= max;
        let unit_fine = written.unit.chars().count() <= UNIT_MAX;
        if !titled(&written.title, TITLE_MAX) || !unit_fine {
            return Err(ParamError::Title(name));
        }
        let (param, title, unit) = (
            written.name.clone(),
            written.title.clone(),
            written.unit.clone(),
        );
        let shape = judged(written, &name)?;
        Ok(Self {
            name: param,
            title,
            unit,
            shape,
        })
    }
}

/// La nature jugée du paramètre `name` : les champs de sa nature, et
/// aucun d'une autre.
fn judged(mut written: Written, name: &str) -> Result<Shape, ParamError> {
    let bounds = || ParamError::Bounds(name.to_owned());
    if foreign(&written) {
        return Err(bounds());
    }
    let given = written.default.take();
    match (written.nature, given) {
        (Nature::Number, Some(Given::Number(default))) => {
            numbered(&written, default).ok_or_else(bounds)
        }
        (Nature::Switch, given @ (None | Some(Given::Switch(_)))) => {
            let default = matches!(given, Some(Given::Switch(true)));
            let on = written.on.unwrap_or_else(|| "1".to_owned());
            let off = written.off.unwrap_or_else(|| "0".to_owned());
            written_text(&on, name)?;
            written_text(&off, name)?;
            Ok(Shape::Switch { default, on, off })
        }
        (Nature::Color, Some(Given::Text(text))) => {
            let default = text.parse().map_err(|_| bounds())?;
            Ok(Shape::Color { default })
        }
        (Nature::Choice, Some(Given::Text(text))) => {
            let default =
                EffectToken::new(&text).map_err(|_| ParamError::Choices(name.to_owned()))?;
            chosen(default, written.options.unwrap_or_default(), name)
        }
        _ => Err(bounds()),
    }
}

/// Vrai si `written` porte un champ d'une autre nature que la sienne.
fn foreign(written: &Written) -> bool {
    let numeric = written.min.is_some() || written.max.is_some() || written.scale.is_some();
    let switched = written.on.is_some() || written.off.is_some();
    let listed = written.options.is_some();
    match written.nature {
        Nature::Number => switched || listed,
        Nature::Switch => numeric || listed,
        Nature::Color => numeric || switched || listed,
        Nature::Choice => numeric || switched,
    }
}

/// Le nombre de défaut `default` que `written` borne, s'il tient.
fn numbered(written: &Written, default: i32) -> Option<Shape> {
    let (min, max) = (written.min?, written.max?);
    let scale = written.scale.unwrap_or(1);
    let fine = min <= default && default <= max && SCALES.contains(&scale);
    fine.then_some(Shape::Number {
        min,
        max,
        default,
        scale,
    })
}

/// Un choix jugé : de 1 à 12 options distinctes, `default` parmi elles.
fn chosen(default: EffectToken, options: Vec<Choice>, name: &str) -> Result<Shape, ParamError> {
    let mut ids: Vec<&EffectToken> = options.iter().map(|choice| &choice.id).collect();
    ids.sort();
    ids.dedup();
    let distinct = ids.len() == options.len() && (1..=CHOICES_MAX).contains(&ids.len());
    if !distinct || !ids.contains(&&default) {
        return Err(ParamError::Choices(name.to_owned()));
    }
    for choice in &options {
        written_text(&choice.value, name)?;
        if choice.title.trim().is_empty() || choice.title.chars().count() > TITLE_MAX {
            return Err(ParamError::Title(name.to_owned()));
        }
    }
    Ok(Shape::Choice { default, options })
}

/// Ce qu'un booléen ou un choix écrit dans le filtre, jugé comme le texte
/// fixe d'un gabarit.
fn written_text(value: &str, name: &str) -> Result<(), ParamError> {
    let empty = value.is_empty() || value.chars().count() > TITLE_MAX;
    let checked = if empty {
        Err(TemplateError::Length)
    } else {
        fixed(value)
    };
    checked.map_err(|source| ParamError::Written {
        name: name.to_owned(),
        source,
    })
}
