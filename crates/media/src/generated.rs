//! Les médias générés (SV-512, ADR 0021) : un média que le projet garde
//! comme une recette — une extension, un de ses générateurs, des valeurs —
//! et dont le fichier produit vit dans le cache du projet.
//!
//! - `spec.rs` juge ce que le manifeste d'une extension dit d'un
//!   générateur, `param.rs` chacun de ses paramètres et chaque valeur
//!   qu'on lui donne ;
//! - `recipe.rs` fait une recette de valeurs jugées, et sa clé de cache.
//!
//! **Le code n'est jamais ici.** Une recette nomme un générateur
//! qu'une extension installée apporte ; ce crate ne lance rien, il juge
//! des valeurs et hache. Qui lance le générateur, et quand, est à
//! l'appelant (`mcp`, le binaire du serveur).
//!
//! **L'index garde la recette à côté de l'entrée** ([`Generated`],
//! `index/generated_entry.rs`) : tant qu'aucune génération n'a abouti, le
//! média n'a pas d'entrée, mais il a une durée et une forme, celles de sa
//! recette, et un clip peut déjà le citer. Une fois généré, son entrée est
//! celle de n'importe quel fichier — le rendu, l'aperçu et la lecture le
//! lisent sans rien savoir de son origine.

use serde::{Deserialize, Serialize};

pub use self::param::{Param, ParamKind, WrittenParam};
pub use self::recipe::{Asked, Recipe, ValueError};
pub use self::spec::{GeneratorSpec, Output, WrittenGenerator};

mod anchor;
mod param;
mod recipe;
mod spec;
#[cfg(test)]
mod tests;

/// Un média généré, tel que l'index le garde.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Generated {
    /// De quoi le refaire.
    pub recipe: Recipe,
    /// La clé du fichier que l'entrée du média sert ; `None` tant
    /// qu'aucune génération n'a abouti. Elle peut être celle d'une
    /// recette d'avant : le média garde son ancien fichier jusqu'à ce que
    /// le nouveau soit prêt (ADR 0021, point 3).
    pub served: Option<String>,
}
