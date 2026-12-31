//! Le master que la timeline porte (SV-475) : lu par le rendu et la
//! fenêtre, écrit par l'éditeur, qui le défait.

use crate::master::Master;
use crate::timeline::Timeline;

impl Timeline {
    /// La cible de sonie et le plafond de crête du master ;
    /// [`Master::OFF`] tant qu'aucun n'est posé.
    #[must_use]
    pub const fn master(&self) -> Master {
        self.master
    }

    /// Pose `master` et rend celui d'avant ; l'éditeur le fait en le
    /// gardant pour le défaire ([`Editor::set_master`](crate::Editor::set_master)).
    pub const fn set_master(&mut self, master: Master) -> Master {
        std::mem::replace(&mut self.master, master)
    }
}
