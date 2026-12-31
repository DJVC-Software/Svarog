//! Les effets d'extension d'un clip dans l'éditeur (SV-510) : la liste
//! s'écrit entière, en un pas, comme l'image (`look.rs`). La carte de
//! l'inspecteur ajoute, règle, éteint, retire et réordonne : un pas par
//! geste, que Ctrl+Z défait d'un coup.

use crate::clip::{ExtensionEffect, Look};
use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::editor::look::SetLook;
use crate::error::Error;
use crate::ids::ClipId;

impl Editor {
    /// Donne au clip `clip` la liste entière de ses effets d'extension,
    /// dans l'ordre où ils s'appliquent. Se défait en lui rendant la liste
    /// d'avant. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée.
    /// Rien n'est écrit sur refus.
    pub fn set_extension_effects(
        &mut self,
        clip: ClipId,
        effects: Vec<ExtensionEffect>,
    ) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::Extensions(effects),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetExtensionEffects)
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeMap;

    use crate::clip::{EffectToken, EffectValue, ExtensionEffect};
    use crate::editor::kind::EditKind;
    use crate::editor::tests::{editor, placed};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    /// Le grain de l'extension « retro », à `amount`.
    fn grain(amount: i32) -> Result<ExtensionEffect, Box<dyn std::error::Error>> {
        let values = BTreeMap::from([(EffectToken::new("amount")?, EffectValue::Number(amount))]);
        Ok(ExtensionEffect {
            extension: EffectToken::new("retro")?,
            effect: EffectToken::new("grain")?,
            enabled: true,
            values,
        })
    }

    #[test]
    fn set_extension_effects_is_one_step_undone_to_the_list_before() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        editor.set_extension_effects(clip.id, vec![grain(40)?])?;
        editor.set_extension_effects(clip.id, vec![grain(40)?, grain(10)?])?;
        let listed = |editor: &crate::Editor| {
            editor
                .timeline()
                .clip(clip.id)
                .map(|(_, placed)| placed.extension_effects.clone())
        };
        assert_eq!(listed(&editor), Some(vec![grain(40)?, grain(10)?]));
        assert_eq!(editor.undo()?, EditKind::SetExtensionEffects);
        assert_eq!(listed(&editor), Some(vec![grain(40)?]));
        Ok(())
    }
}
