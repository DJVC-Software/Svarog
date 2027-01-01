//! Le contenu d'un bloc imbriqué changé sur place (SV-526) : un geste fait
//! dans le bloc ouvert, ou un retour d'historique qui le remet.
//!
//! **Le bloc garde son identifiant, son nom et le fichier qu'il sert.**
//! Les clips qui le citent n'ont rien à apprendre ; sa clé change avec
//! son contenu, et le fichier d'avant reste servi jusqu'à l'adoption du
//! rendu neuf : le clip bascule quand ce fichier est prêt, jamais sur un
//! trou.

use svarog_timeline::{MediaId, Nest};

use super::MediaIndex;
use crate::domain::Error;

impl MediaIndex {
    /// Donne au bloc `id` le contenu `nest`, et rend celui d'avant.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si `id` n'est pas un bloc ; rien n'est
    /// alors écrit.
    pub fn renest(&mut self, id: MediaId, nest: Nest) -> Result<Nest, Error> {
        let nested = self.nested.get_mut(&id).ok_or(Error::UnknownMedia { id })?;
        Ok(std::mem::replace(&mut nested.nest, nest))
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{FrameRate, IdGen, MediaId};

    use super::super::nested_entry::tests::{content, settings};
    use super::super::tests::one_entry;
    use crate::domain::Error;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn a_renested_block_keeps_its_name_and_serves_the_old_file_under_a_new_key() -> TestResult {
        let (mut index, media) = one_entry()?;
        let mut ids = IdGen::new();
        let _: MediaId = ids.fresh()?;
        let first = content(&index, media, 2)?;
        let block = index.pose_nest(&mut ids, first.clone(), FrameRate::FPS_25)?;
        let before = index.nest_key(block, settings(1280)?);
        let old = index.renest(block, content(&index, media, 1)?)?;
        assert_eq!(old, first);
        let nested = index.nested(block).ok_or("bloc perdu")?;
        assert_eq!(nested.name, "Bloc 1");
        assert_ne!(index.nest_key(block, settings(1280)?), before);
        Ok(())
    }

    #[test]
    fn renesting_a_media_that_is_no_block_is_refused() -> TestResult {
        let (mut index, media) = one_entry()?;
        let nest = content(&index, media, 2)?;
        let refused = index.renest(media, nest);
        assert!(matches!(refused, Err(Error::UnknownMedia { id }) if id == media));
        Ok(())
    }
}
