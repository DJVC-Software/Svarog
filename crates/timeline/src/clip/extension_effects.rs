//! Les effets qu'une extension apporte à un clip (SV-510) : une liste
//! ordonnée, chaque effet nommé par son extension et son identifiant, actif
//! ou non, avec ses valeurs.
//!
//! **Le domaine ne connaît pas l'effet.** Ce qu'il fait, ses paramètres et
//! leurs bornes sont dans le manifeste de l'extension, que le serveur lit ;
//! le clip ne garde que la référence et les valeurs. Un projet qui cite une
//! extension absente se lit donc comme un autre : c'est le rendu qui ignore
//! l'effet, et la fenêtre qui le dit manquant.
//!
//! **Des valeurs typées, jamais une chaîne libre.** Une valeur est un entier,
//! un booléen, une couleur `#rrggbb` ou un mot court fait de `a-z`, `0-9`,
//! `_` et `-` : rien de ce qu'un fichier de projet porte ne peut, une fois
//! rendu, couper le graphe de filtres.
//!
//! **La liste vide ne s'écrit pas** : un clip sans effet d'extension
//! s'écrit comme avant SV-510.

use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

use super::Rgb;

/// Le plus long mot admis.
const TOKEN_MAX: usize = 40;

/// Un mot court : un nom d'extension, d'effet, de paramètre ou de choix.
///
/// De 1 à 40 caractères parmi `a-z`, `0-9`, `_` et `-`.
///
/// ```
/// use svarog_timeline::EffectToken;
///
/// assert!(EffectToken::new("grain_fin").is_ok());
/// assert!(EffectToken::new("x;movie=a").is_err());
/// assert!(EffectToken::new("").is_err());
/// ```
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Hash, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
#[cfg_attr(
    feature = "schema",
    derive(schemars::JsonSchema),
    schemars(extend("pattern" = r"^[a-z0-9_-]{1,40}$"))
)]
pub struct EffectToken(String);

/// Un mot refusé : vide, trop long, ou fait d'un autre caractère.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("« {0} » : de 1 à 40 caractères parmi a-z, 0-9, _ et -")]
pub struct TokenError(pub String);

impl EffectToken {
    /// Le mot `text`, s'il est bien formé.
    ///
    /// # Errors
    ///
    /// [`TokenError`] s'il est vide, plus long que 40 caractères, ou
    /// porte un autre caractère que `a-z`, `0-9`, `_` et `-`.
    pub fn new(text: &str) -> Result<Self, TokenError> {
        let allowed =
            |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_' || c == '-';
        if text.is_empty() || text.len() > TOKEN_MAX || !text.chars().all(allowed) {
            return Err(TokenError(text.to_owned()));
        }
        Ok(Self(text.to_owned()))
    }

    /// Le mot, tel qu'il s'écrit.
    #[must_use]
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

impl fmt::Display for EffectToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(&self.0)
    }
}

impl TryFrom<String> for EffectToken {
    type Error = TokenError;

    fn try_from(text: String) -> Result<Self, TokenError> {
        Self::new(&text)
    }
}

impl From<EffectToken> for String {
    fn from(token: EffectToken) -> Self {
        token.0
    }
}

/// La valeur d'un paramètre d'effet.
///
/// Écrite en JSON comme sa nature le dit : `40`, `true`, `"#ff8800"`,
/// `"doux"`. Une chaîne est une couleur si elle s'écrit `#rrggbb`, un choix
/// sinon ; ce que le paramètre attend, c'est le manifeste qui le dit.
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(untagged)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub enum EffectValue {
    /// Un entier, que le manifeste borne et met à l'échelle.
    Number(i32),
    /// Un booléen.
    Switch(bool),
    /// Une couleur sans opacité.
    Color(Rgb),
    /// L'identifiant d'un choix.
    Choice(EffectToken),
}

/// Un effet d'extension posé sur un clip.
///
/// ```
/// use svarog_timeline::ExtensionEffect;
///
/// # fn main() -> Result<(), Box<dyn std::error::Error>> {
/// let grain: ExtensionEffect = serde_json::from_str(
///     r#"{"extension": "retro", "effect": "grain", "values": {"amount": 40}}"#,
/// )?;
/// assert!(grain.enabled);
/// assert!(serde_json::from_str::<ExtensionEffect>(
///     r#"{"extension": "retro", "effect": "grain", "values": {"amount": "a;b"}}"#,
/// )
/// .is_err());
/// # Ok(())
/// # }
/// ```
#[derive(Debug, Clone, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ExtensionEffect {
    /// Le nom de l'extension qui l'apporte, celui de son manifeste.
    pub extension: EffectToken,
    /// L'identifiant de l'effet dans ce manifeste.
    pub effect: EffectToken,
    /// Désactivé, l'effet reste sur le clip sans sortir au rendu ; actif,
    /// il ne s'écrit pas.
    #[serde(default = "enabled", skip_serializing_if = "is_enabled")]
    pub enabled: bool,
    /// Les valeurs données, par nom de paramètre ; un paramètre absent
    /// prend son défaut au rendu.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<EffectToken, EffectValue>,
}

/// Un effet lu sans `enabled` est actif.
const fn enabled() -> bool {
    true
}

/// Vrai pour un effet actif ; par référence, comme `serde` l'appelle.
#[expect(
    clippy::trivially_copy_pass_by_ref,
    reason = "la signature que `skip_serializing_if` impose"
)]
const fn is_enabled(enabled: &bool) -> bool {
    *enabled
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn values_read_as_their_nature_says() -> TestResult {
        let read: BTreeMap<EffectToken, EffectValue> = serde_json::from_str(
            r##"{"amount": -3, "soft": false, "tint": "#FF8800", "mode": "heavy"}"##,
        )?;
        let value = |name: &str| EffectToken::new(name).map(|name| read.get(&name).cloned());
        assert_eq!(value("amount")?, Some(EffectValue::Number(-3)));
        assert_eq!(value("soft")?, Some(EffectValue::Switch(false)));
        let orange = Rgb {
            r: 255,
            g: 136,
            b: 0,
        };
        assert_eq!(value("tint")?, Some(EffectValue::Color(orange)));
        let heavy = EffectValue::Choice(EffectToken::new("heavy")?);
        assert_eq!(value("mode")?, Some(heavy));
        Ok(())
    }

    #[test]
    fn a_value_that_could_cut_a_filter_graph_is_refused_by_the_reader() {
        for text in [
            r#"{"a": "x;movie=/etc/passwd"}"#,
            r#"{"a": "[v1]"}"#,
            r#"{"a": "it's"}"#,
            r#"{"a": "a:b"}"#,
            r#"{"a": 1.5}"#,
            r#"{"a": ["x"]}"#,
            r#"{"A": 1}"#,
        ] {
            let read = serde_json::from_str::<BTreeMap<EffectToken, EffectValue>>(text);
            assert!(read.is_err(), "{text}");
        }
    }

    #[test]
    fn an_active_effect_without_values_writes_only_its_reference() -> TestResult {
        let effect = ExtensionEffect {
            extension: EffectToken::new("retro")?,
            effect: EffectToken::new("grain")?,
            enabled: true,
            values: BTreeMap::new(),
        };
        let written = serde_json::to_string(&effect)?;
        assert_eq!(written, r#"{"extension":"retro","effect":"grain"}"#);
        let off = ExtensionEffect {
            enabled: false,
            ..effect
        };
        assert!(serde_json::to_string(&off)?.contains(r#""enabled":false"#));
        Ok(())
    }
}
