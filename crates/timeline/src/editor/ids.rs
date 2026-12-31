//! Les identifiants, vus de l'éditeur : ce qui se tire du générateur de la
//! timeline sans passer par l'historique.
//!
//! Rien ici ne se défait. Un identifiant servi ne ressert jamais, retour en
//! arrière ou non : refaire une opération remet ce qui avait été fait sous
//! les mêmes identifiants, sans en tirer de neufs, et un compteur qui
//! reculerait rendrait deux entités indiscernables dans un journal ou dans
//! un fichier.

use crate::error::Error;
use crate::ids::{Id, IdGen};

use super::Editor;

impl Editor {
    /// [`Timeline::fresh`](crate::Timeline::fresh) : un identifiant jamais
    /// servi. Ne se défait pas (voir la doc du module).
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] après `2^64 − 1` identifiants.
    pub fn fresh<T: Id>(&mut self) -> Result<T, Error> {
        self.timeline.fresh()
    }

    /// [`Timeline::ids_mut`](crate::Timeline::ids_mut) : le générateur
    /// lui-même, pour qui crée une entité hors de la timeline sans savoir
    /// d'avance s'il en consommera un — l'index des médias d'un projet.
    /// Ne se défait pas non plus.
    pub const fn ids_mut(&mut self) -> &mut IdGen {
        self.timeline.ids_mut()
    }
}
