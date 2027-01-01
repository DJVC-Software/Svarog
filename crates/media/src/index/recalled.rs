//! Retirer une recette posée, et la reposer sous son identifiant
//! (SV-518) : ce qu'un retour et une reprise de la pose demandent.
//!
//! **L'identifiant ne change pas.** Le générateur d'identifiants ne
//! recule jamais (`MediaIndex::remove`) : celui d'une recette retirée ne
//! sera rendu à personne d'autre, si bien que la reprise peut la reposer
//! sous lui, et qu'un clip refait par la reprise suivante le retrouve.

use svarog_timeline::MediaId;

use super::MediaIndex;
use crate::generated::{Generated, Recipe};

impl MediaIndex {
    /// Retire le média généré `id`, sa recette et le fichier qu'il
    /// servait, et rend ce que l'index en savait ; `None` s'il n'est pas
    /// généré, et rien ne change.
    ///
    /// L'index ne sait pas qui cite le média : c'est à l'appelant de ne
    /// pas retirer ce que la timeline nomme.
    pub fn withdraw(&mut self, id: MediaId) -> Option<Generated> {
        let generated = self.generated.remove(&id)?;
        self.entries.remove(&id);
        Some(generated)
    }

    /// Pose `recipe` sous `id`, sans fichier, comme une pose neuve ; une
    /// recette déjà posée sous `id` est réglée, son fichier gardé.
    pub fn repose(&mut self, id: MediaId, recipe: Recipe) {
        self.generated
            .entry(id)
            .and_modify(|known| known.recipe = recipe.clone())
            .or_insert(Generated {
                recipe,
                served: None,
            });
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, IdGen, Timecode};

    use crate::generated::{Output, Recipe};
    use crate::index::MediaIndex;

    type TestResult = Result<(), Box<dyn StdError>>;

    fn titled(title: &str) -> Result<Recipe, Box<dyn StdError>> {
        Ok(Recipe {
            extension: "graphes".to_owned(),
            generator: "barres".to_owned(),
            output: Output::Video,
            values: [("title".to_owned(), serde_json::json!(title))].into(),
            duration: Timecode::new(4, 1)?,
            frame_rate: FrameRate::FPS_30,
            width: 640,
            height: 360,
        })
    }

    #[test]
    fn a_withdrawn_recipe_leaves_the_index_and_is_handed_back() -> TestResult {
        let mut index = MediaIndex::default();
        let id = index.pose(&mut IdGen::new(), titled("Budget")?)?;
        let gone = index.withdraw(id).ok_or("rien de retiré")?;
        assert_eq!(gone.recipe, titled("Budget")?);
        assert!(index.generated(id).is_none());
        assert!(
            index.withdraw(id).is_none(),
            "un second retrait ne rend rien"
        );
        Ok(())
    }

    #[test]
    fn a_reposed_recipe_comes_back_under_its_identifier_without_a_file() -> TestResult {
        let mut index = MediaIndex::default();
        let id = index.pose(&mut IdGen::new(), titled("Budget")?)?;
        index.withdraw(id);
        index.repose(id, titled("Loyers")?);
        let back = index.generated(id).ok_or("rien de reposé")?;
        assert_eq!(back.recipe, titled("Loyers")?);
        assert_eq!(back.served, None);
        Ok(())
    }
}
