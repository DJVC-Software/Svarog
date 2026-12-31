//! Le master dans l'éditeur (SV-475) : le poser se défait en remettant
//! celui d'avant ; le même deux fois n'écrit rien et ne se garde pas.

use crate::editor::Editor;
use crate::editor::command::{Applied, Command, Inverse};
use crate::editor::kind::EditKind;
use crate::error::Error;
use crate::master::Master;
use crate::timeline::Timeline;

/// [`Timeline::set_master`].
struct SetMaster(Master);

impl Command for SetMaster {
    type Output = ();

    fn apply(&self, timeline: &mut Timeline) -> Result<Applied<()>, Error> {
        let before = timeline.set_master(self.0);
        let inverse = (before != self.0).then(|| {
            let inverse: Inverse = Box::new(Self(before));
            inverse
        });
        Ok(((), inverse))
    }
}

impl Editor {
    /// Pose le master du projet : la cible de sonie et le plafond de
    /// crête que l'export tient ; se défait en remettant le précédent.
    ///
    /// # Errors
    ///
    /// Aucune aujourd'hui : le master est valide dès sa construction. Le
    /// `Result` est celui de l'historique.
    pub fn set_master(&mut self, master: Master) -> Result<(), Error> {
        self.history
            .execute(&mut self.timeline, &SetMaster(master), EditKind::SetMaster)
    }
}

#[cfg(test)]
mod tests {
    use crate::editor::tests::editor;

    use super::*;

    #[test]
    fn a_master_undoes_to_the_previous_one_and_the_same_twice_is_one_step()
    -> Result<(), Box<dyn std::error::Error>> {
        let mut editor = editor()?;
        let network = Master::new(Some(-140), Some(-10))?;
        editor.set_master(network)?;
        editor.set_master(network)?;
        assert_eq!(editor.timeline().master(), network);
        assert_eq!(editor.undo()?, EditKind::SetMaster);
        assert_eq!(editor.timeline().master(), Master::OFF, "un seul pas");
        editor.redo()?;
        assert_eq!(editor.timeline().master(), network);
        Ok(())
    }
}
