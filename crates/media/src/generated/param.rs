//! Un paramètre de générateur (SV-512, ADR 0021) : ce que le manifeste
//! en écrit, jugé une fois au chargement, puis chaque valeur qu'on lui
//! donne, jugée contre lui.
//!
//! **Une valeur se range sous une seule écriture.** Un nombre entier
//! s'écrit sans décimale, une couleur en `#rrggbbaa` minuscules : deux
//! écritures de la même valeur donneraient deux clés de cache, et une
//! recette inchangée se régénérerait.
//!
//! **Le chemin d'un fichier n'est jugé ici que dans sa forme** : absolu,
//! ou relatif au dossier du projet sans en sortir (SV-518), d'une
//! extension que le manifeste admet. Qu'il tombe sous une racine
//! autorisée, c'est la frontière qui le reçoit qui le juge
//! (docs/INGENIERIE.md § 7), avant que la clé n'en lise le contenu.

use serde::Deserialize;
use serde_json::Value;

use self::value::{fallback, judge};

mod value;

/// Le plus long texte qu'un paramètre admet, quoi que le manifeste dise.
const TEXT_CEILING: usize = 2_000;
/// La longueur d'un texte quand le manifeste ne la borne pas.
const TEXT_DEFAULT_MAX: usize = 200;
/// Le plus de choix qu'une liste porte.
const CHOICES_MAX: usize = 64;
/// La plus longue étiquette admise : nom, titre, choix, groupe.
const LABEL_MAX: usize = 100;

/// Ce qu'un paramètre accepte.
#[derive(Clone, Debug, PartialEq)]
pub enum ParamKind {
    /// Un nombre de `min` à `max`, par pas de `step` depuis `min` s'il y
    /// en a un.
    Number {
        /// La plus petite valeur admise.
        min: f64,
        /// La plus grande valeur admise.
        max: f64,
        /// Le pas, strictement positif.
        step: Option<f64>,
    },
    /// Vrai ou faux.
    Bool,
    /// Une couleur, écrite `#rrggbb` ou `#rrggbbaa`.
    Color,
    /// Un texte d'au plus `max_length` caractères.
    Text {
        /// Le plus de caractères admis.
        max_length: usize,
    },
    /// L'un des `choices`.
    Choice {
        /// Les valeurs admises, dans l'ordre du manifeste.
        choices: Vec<String>,
    },
    /// Un fichier choisi par l'utilisateur, d'une de ces extensions.
    File {
        /// Les extensions admises, en minuscules, sans point.
        extensions: Vec<String>,
    },
}

// Les bornes d'un nombre sont jugées finies au chargement (`judged`) :
// l'égalité y est réflexive, et un manifeste se compare à lui-même.
impl Eq for ParamKind {}

/// Un paramètre, tel que le manifeste le déclare, jugé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Param {
    /// Son nom, la clé de sa valeur : `[a-z0-9_]`, 1 à 40 caractères.
    pub name: String,
    /// Son étiquette ; son nom si le manifeste n'en donne pas.
    pub title: String,
    /// L'aide qui l'accompagne ; vide sans elle.
    pub description: String,
    /// Le groupe où l'inspecteur le range (SV-513) ; aucun sans lui.
    pub group: Option<String>,
    /// Ce qu'il accepte.
    pub kind: ParamKind,
    /// Sa valeur de départ, déjà jugée ; `null` pour un fichier, que
    /// l'utilisateur choisit toujours.
    pub default: Value,
}

/// Ce que le manifeste écrit d'un paramètre, avant jugement.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenParam {
    name: String,
    #[serde(default)]
    title: Option<String>,
    #[serde(default)]
    description: String,
    #[serde(default)]
    group: Option<String>,
    kind: String,
    #[serde(default)]
    default: Option<Value>,
    #[serde(default)]
    min: Option<f64>,
    #[serde(default)]
    max: Option<f64>,
    #[serde(default)]
    step: Option<f64>,
    #[serde(default)]
    max_length: Option<usize>,
    #[serde(default)]
    choices: Option<Vec<String>>,
    #[serde(default)]
    extensions: Option<Vec<String>>,
}

impl WrittenParam {
    /// Le paramètre, jugé ; ou la phrase qui dit pourquoi il est refusé.
    ///
    /// # Errors
    ///
    /// La règle enfreinte, en clair, le paramètre nommé.
    pub fn judged(self) -> Result<Param, String> {
        let name = self.name.clone();
        let named = |reason: String| format!("paramètre « {name} » : {reason}");
        if !is_name(&self.name) {
            return Err(named(
                "nom fait de a-z, 0-9 et _, de 1 à 40 caractères".into(),
            ));
        }
        let kind = self.kind().map_err(named)?;
        self.strays().map_err(named)?;
        let default = match (&kind, self.default) {
            (ParamKind::File { .. }, Some(_)) => {
                return Err(named("un fichier n'a pas de valeur par défaut".into()));
            }
            (ParamKind::File { .. }, None) => Value::Null,
            (kind, Some(given)) => judge(kind, &given).map_err(named)?,
            (kind, None) => fallback(kind).ok_or_else(|| named("default manque".into()))?,
        };
        let label = |text: Option<String>| text.filter(|text| !text.trim().is_empty());
        let title = label(self.title).unwrap_or_else(|| self.name.clone());
        let group = label(self.group);
        let long = [Some(&title), group.as_ref()]
            .into_iter()
            .flatten()
            .any(|text| text.chars().count() > LABEL_MAX);
        if long || self.description.chars().count() > TEXT_CEILING {
            return Err(named("titre, groupe ou description trop long".into()));
        }
        Ok(Param {
            name: self.name,
            title,
            description: self.description,
            group,
            kind,
            default,
        })
    }

    /// Le genre écrit, avec les champs qu'il demande.
    fn kind(&self) -> Result<ParamKind, String> {
        match self.kind.as_str() {
            "number" => number(self.min, self.max, self.step),
            "bool" => Ok(ParamKind::Bool),
            "color" => Ok(ParamKind::Color),
            "text" => {
                let max_length = self.max_length.unwrap_or(TEXT_DEFAULT_MAX);
                if !(1..=TEXT_CEILING).contains(&max_length) {
                    return Err(format!("max_length de 1 à {TEXT_CEILING}"));
                }
                Ok(ParamKind::Text { max_length })
            }
            "choice" => choices(self.choices.clone().unwrap_or_default()),
            "file" => extensions(self.extensions.clone().unwrap_or_default()),
            other => Err(format!(
                "kind « {other} » : number, bool, color, text, choice ou file"
            )),
        }
    }

    /// Rien, ou le premier champ écrit pour un autre genre que le sien :
    /// un `min` sur un texte est une faute de l'auteur, pas un détail.
    fn strays(&self) -> Result<(), String> {
        let given = [
            ("min", self.min.is_some(), "number"),
            ("max", self.max.is_some(), "number"),
            ("step", self.step.is_some(), "number"),
            ("max_length", self.max_length.is_some(), "text"),
            ("choices", self.choices.is_some(), "choice"),
            ("extensions", self.extensions.is_some(), "file"),
        ];
        match given
            .into_iter()
            .find(|(_, present, owner)| *present && *owner != self.kind)
        {
            Some((field, _, owner)) => Err(format!("{field} ne sert qu'au genre {owner}")),
            None => Ok(()),
        }
    }
}

impl Param {
    /// `value` sous sa seule écriture, si ce paramètre l'admet.
    ///
    /// # Errors
    ///
    /// Pourquoi elle ne l'est pas, en clair, sans le nom du paramètre.
    pub fn judge(&self, value: &Value) -> Result<Value, String> {
        judge(&self.kind, value)
    }
}

fn number(min: Option<f64>, max: Option<f64>, step: Option<f64>) -> Result<ParamKind, String> {
    let (Some(min), Some(max)) = (min, max) else {
        return Err("un nombre demande min et max".into());
    };
    let finite = min.is_finite() && max.is_finite() && step.is_none_or(f64::is_finite);
    if !finite || min > max || step.is_some_and(|step| step <= 0.0) {
        return Err("min ≤ max, finis, et un pas strictement positif".into());
    }
    Ok(ParamKind::Number { min, max, step })
}

fn choices(choices: Vec<String>) -> Result<ParamKind, String> {
    let fine = |choice: &String| !choice.trim().is_empty() && choice.chars().count() <= LABEL_MAX;
    let unique = choices
        .iter()
        .enumerate()
        .all(|(rank, choice)| !choices[..rank].contains(choice));
    if choices.is_empty() || choices.len() > CHOICES_MAX || !choices.iter().all(fine) || !unique {
        return Err(format!(
            "choices : de 1 à {CHOICES_MAX} choix distincts, non vides"
        ));
    }
    Ok(ParamKind::Choice { choices })
}

fn extensions(extensions: Vec<String>) -> Result<ParamKind, String> {
    let fine = |ext: &String| {
        (1..=10).contains(&ext.len())
            && ext
                .bytes()
                .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit())
    };
    if extensions.is_empty() || !extensions.iter().all(fine) {
        return Err("extensions : au moins une, en a-z et 0-9, sans point".into());
    }
    Ok(ParamKind::File { extensions })
}

/// Vrai pour un nom de paramètre : `[a-z0-9_]`, de 1 à 40 caractères.
fn is_name(name: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_';
    (1..=40).contains(&name.len()) && name.bytes().all(allowed)
}
