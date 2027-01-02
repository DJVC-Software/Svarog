//! Une transition d'extension telle que son manifeste la décrit
//! (SV-552) : son identifiant, son titre, et la forme d'`xfade` qui la
//! rend, prise dans la liste blanche (`xfade.rs`). Et sa place dans le
//! livre : le serveur range les transitions des extensions actives à côté
//! de leurs effets, et le compilateur y lit le nom à donner à `xfade`.

use serde::Deserialize;
use svarog_timeline::{EffectToken, ExtensionTransition};

use super::EffectBook;
use super::xfade::admitted;

/// Le plus long titre admis : celui d'un effet.
const TITLE_MAX: usize = 80;

/// Une transition jugée.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct TransitionDef {
    /// Son identifiant dans le manifeste.
    pub id: EffectToken,
    /// Son nom affiché.
    pub title: String,
    /// La forme d'`xfade` qui la rend, un nom de la liste blanche.
    pub xfade: &'static str,
}

/// Pourquoi une transition est refusée : ce que Réglages montre.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TransitionError {
    /// Le titre est vide ou trop long.
    #[error("transition « {0} » : titre vide ou de plus de 80 caractères")]
    Title(String),
    /// La forme n'est pas dans la liste blanche d'`xfade`.
    #[error(
        "transition « {transition} » : « {xfade} » n'est pas une forme d'xfade admise (ni custom, ni expression)"
    )]
    Xfade {
        /// La transition.
        transition: String,
        /// Le nom refusé.
        xfade: String,
    },
}

/// Ce que le manifeste écrit d'une transition.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Written {
    id: EffectToken,
    title: String,
    xfade: String,
}

// Écrit à la main : dérivé, `serde` lirait le `&'static str` comme un
// emprunt au texte, et ne lirait plus que des textes `'static`.
impl<'de> Deserialize<'de> for TransitionDef {
    fn deserialize<D: serde::Deserializer<'de>>(reader: D) -> Result<Self, D::Error> {
        let written = Written::deserialize(reader)?;
        Self::try_from(written).map_err(serde::de::Error::custom)
    }
}

impl TryFrom<Written> for TransitionDef {
    type Error = TransitionError;

    fn try_from(written: Written) -> Result<Self, TransitionError> {
        let title = &written.title;
        if title.trim().is_empty() || title.chars().count() > TITLE_MAX {
            return Err(TransitionError::Title(written.id.to_string()));
        }
        let xfade = admitted(&written.xfade).ok_or_else(|| TransitionError::Xfade {
            transition: written.id.to_string(),
            xfade: written.xfade.clone(),
        })?;
        Ok(Self {
            id: written.id,
            title: written.title,
            xfade,
        })
    }
}

impl EffectBook {
    /// Range les transitions `transitions` de l'extension `extension` ;
    /// une transition de même nom déjà rangée est remplacée.
    pub fn add_transitions(
        &mut self,
        extension: &EffectToken,
        transitions: impl IntoIterator<Item = TransitionDef>,
    ) {
        for transition in transitions {
            self.transitions
                .insert((extension.clone(), transition.id.clone()), transition);
        }
    }

    /// La définition de la transition que `placed` nomme, si une
    /// extension active l'apporte.
    #[must_use]
    pub fn transition(&self, placed: &ExtensionTransition) -> Option<&TransitionDef> {
        let key = (placed.extension.clone(), placed.transition.clone());
        self.transitions.get(&key)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    fn read(text: &str) -> Result<TransitionDef, String> {
        toml::from_str(text).map_err(|error| error.message().to_owned())
    }

    #[test]
    fn a_listed_xfade_shape_is_read() -> TestResult {
        let read = read(
            r#"id = "vent-droite"
title = "Vent droit"
xfade = "hlwind""#,
        )?;
        assert_eq!(read.xfade, "hlwind");
        assert_eq!(read.title, "Vent droit");
        Ok(())
    }

    #[test]
    fn a_shape_outside_the_list_is_refused_with_its_reason() {
        for xfade in ["custom", "blend", "fade:expr=A", "diagonal", ""] {
            let text = format!("id = \"x\"\ntitle = \"X\"\nxfade = \"{xfade}\"");
            let refused = read(&text).err().unwrap_or_default();
            assert!(
                refused.contains("n'est pas une forme d'xfade admise"),
                "{xfade} : {refused}"
            );
        }
    }

    #[test]
    fn an_expression_field_is_refused() {
        let text = "id = \"x\"\ntitle = \"X\"\nxfade = \"fade\"\nexpr = \"A*P\"";
        let refused = read(text).err().unwrap_or_default();
        assert!(refused.contains("unknown field `expr`"), "{refused}");
    }

    #[test]
    fn the_book_finds_a_transition_by_its_extension_and_id() -> TestResult {
        let mut book = EffectBook::new();
        let extension = EffectToken::new("transitions-plus")?;
        book.add_transitions(
            &extension,
            [read("id = \"a\"\ntitle = \"A\"\nxfade = \"diagtl\"")?],
        );
        let placed = ExtensionTransition {
            extension,
            transition: EffectToken::new("a")?,
        };
        assert_eq!(
            book.transition(&placed).map(|def| def.xfade),
            Some("diagtl")
        );
        let other = ExtensionTransition {
            extension: EffectToken::new("autre")?,
            ..placed
        };
        assert_eq!(book.transition(&other), None);
        Ok(())
    }
}
