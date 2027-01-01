//! Les pas d'annexe (SV-513) : une écriture que le projet fait hors de la
//! timeline, posée dans le même historique qu'elle.
//!
//! **Un seul historique, un seul Ctrl+Z.** Le projet garde à côté de la
//! timeline ce qu'elle ne porte pas, la recette d'un média généré ; un
//! réglage de recette doit pourtant se défaire dans l'ordre des gestes,
//! entre un déplacement et un rognage. Deux historiques côte à côte
//! devraient s'entendre sur cet ordre, et sur l'oubli du plus ancien pas.
//! Le pas d'annexe garde donc sa place dans celui-ci, et rien de la
//! timeline : il ne porte que deux textes, l'état d'avant et celui
//! d'après, que l'appelant écrit et relit, et que ce crate ne lit jamais.
//!
//! **Jouer un pas, c'est échanger ses deux textes** : ce qu'il remet
//! devient ce que son inverse remettra. Après un retour ou une reprise,
//! l'appelant lit sur le pas qui vient de passer de l'autre côté
//! ([`Editor::undone_annex`], [`Editor::redone_annex`]) l'état qu'il doit
//! remettre lui-même.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::timeline::Timeline;

use super::History;

/// Un pas d'annexe : jouer remet `to`, et rend le pas qui remettra `from`.
struct Annex {
    to: String,
    from: String,
}

impl Command for Annex {
    type Output = ();

    fn apply(&self, _timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let inverse = Self {
            to: self.from.clone(),
            from: self.to.clone(),
        };
        Ok(((), Some(Box::new(inverse))))
    }

    /// Ce que le pas qui l'a rendu vient de remettre : l'inverse d'un pas
    /// joué remettra ce qu'il y avait avant, et garde ce qui est.
    fn annexed(&self) -> Option<&str> {
        Some(&self.from)
    }
}

impl History {
    /// L'état que le dernier retour a remis, si son pas était une annexe.
    fn undone_annex(&self) -> Option<&str> {
        self.undone.last()?.inverse.annexed()
    }

    /// L'état que la dernière reprise a remis, si son pas était une annexe.
    fn redone_annex(&self) -> Option<&str> {
        self.done.back()?.inverse.annexed()
    }
}

impl Editor {
    /// Pose un pas d'historique pour une écriture que l'appelant vient de
    /// faire hors de la timeline : `before` est l'état qu'un retour doit
    /// remettre, `after` celui qu'une reprise remettra. La timeline ne
    /// change pas ; ce qui pouvait se refaire ne le peut plus, comme après
    /// toute écriture.
    pub fn annex(&mut self, before: String, after: String) {
        let command = Annex {
            to: after,
            from: before,
        };
        // Un pas d'annexe n'écrit rien dans la timeline, et ne refuse
        // donc jamais.
        let _ = self
            .history
            .execute(&mut self.timeline, &command, EditKind::Annex);
    }

    /// Ce que le dernier [`Editor::undo`] a laissé à remettre hors de la
    /// timeline : l'état `before` de son pas, si c'était une annexe.
    #[must_use]
    pub fn undone_annex(&self) -> Option<&str> {
        self.history.undone_annex()
    }

    /// Ce que le dernier [`Editor::redo`] a laissé à remettre hors de la
    /// timeline : l'état `after` de son pas, si c'était une annexe.
    #[must_use]
    pub fn redone_annex(&self) -> Option<&str> {
        self.history.redone_annex()
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::kind::EditKind;
    use crate::editor::tests::{editor, placed};

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn undoing_an_annex_hands_back_the_state_before() -> TestResult {
        let mut editor = editor()?;
        editor.annex("avant".into(), "après".into());
        assert_eq!(editor.undo()?, EditKind::Annex);
        assert_eq!(editor.undone_annex(), Some("avant"));
        Ok(())
    }

    #[test]
    fn redoing_an_annex_hands_back_the_state_after() -> TestResult {
        let mut editor = editor()?;
        editor.annex("avant".into(), "après".into());
        editor.undo()?;
        assert_eq!(editor.redo()?, EditKind::Annex);
        assert_eq!(editor.redone_annex(), Some("après"));
        Ok(())
    }

    #[test]
    fn an_annex_closes_what_could_be_redone_and_writes_no_track() -> TestResult {
        let mut editor = editor()?;
        editor.annex("a".into(), "b".into());
        editor.undo()?;
        let before = serde_json::to_value(editor.timeline())?;
        editor.annex("a".into(), "c".into());
        assert_eq!(editor.redo_position(), 0);
        assert_eq!(serde_json::to_value(editor.timeline())?, before);
        Ok(())
    }

    #[test]
    fn a_timeline_step_hands_back_no_annex() -> TestResult {
        let mut editor = editor()?;
        editor.annex("a".into(), "b".into());
        placed(&mut editor, 0, 2)?;
        editor.undo()?;
        assert_eq!(editor.undone_annex(), None);
        Ok(())
    }
}
