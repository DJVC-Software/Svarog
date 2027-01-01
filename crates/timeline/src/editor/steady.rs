//! La stabilisation d'un clip dans l'éditeur (SV-522) : écrite entière,
//! en un pas, comme l'image (`look.rs`). La section de l'inspecteur
//! règle cinq valeurs ; un pas par valeur ferait défaire à moitié un
//! « Réinitialiser ».

use crate::clip::{Look, Stabilization};
use crate::editor::Editor;
use crate::editor::kind::EditKind;
use crate::editor::look::SetLook;
use crate::error::Error;
use crate::ids::ClipId;

impl Editor {
    /// Donne au clip `clip` la stabilisation `stabilization` entière. Se
    /// défait en lui rendant celle d'avant. Seul le clip nommé change.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownClip`] si aucun clip posé ne porte cet
    /// identifiant ; [`Error::TrackLocked`] si sa piste est verrouillée.
    /// Rien n'est écrit sur refus.
    pub fn set_stabilization(
        &mut self,
        clip: ClipId,
        stabilization: Stabilization,
    ) -> Result<(), Error> {
        let command = SetLook {
            clip,
            look: Look::Stabilization(stabilization),
        };
        self.history
            .execute(&mut self.timeline, &command, EditKind::SetStabilization)
    }
}

#[cfg(test)]
mod tests {
    use crate::clip::Stabilization;
    use crate::editor::kind::EditKind;
    use crate::editor::tests::{editor, placed};
    use crate::level::Level;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn set_stabilization_is_one_step_undone_to_the_one_before() -> TestResult {
        let mut editor = editor()?;
        let (_, clip) = placed(&mut editor, 0, 2)?;
        let on = Stabilization {
            enabled: true,
            ..Stabilization::OFF
        };
        let stronger = Stabilization {
            shakiness: Level::new(9)?,
            ..on
        };
        editor.set_stabilization(clip.id, on)?;
        editor.set_stabilization(clip.id, stronger)?;
        let read = |editor: &crate::Editor| {
            editor
                .timeline()
                .clip(clip.id)
                .map(|(_, placed)| placed.stabilization)
        };
        assert_eq!(read(&editor), Some(stronger));
        assert_eq!(editor.undo()?, EditKind::SetStabilization);
        assert_eq!(read(&editor), Some(on));
        Ok(())
    }
}
