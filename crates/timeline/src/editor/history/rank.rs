//! Ce que l'historique dit de lui-même sans rien parcourir : les deux
//! rangs, le nom de l'opération qui tomberait de chaque côté, et la
//! révision, qui dit qu'une écriture a eu lieu là où les rangs se taisent.
//!
//! Séparé du parcours (`history.rs`) parce que c'est une lecture : rien ici
//! ne touche ni la timeline ni les piles. Un client qui n'a rien écrit —
//! une fenêtre de montage à côté de l'agent — y lit où en est le montage,
//! et l'interface écrit sur son bouton le nom de ce qu'un retour en
//! arrière défera, **avant** de le faire tomber (SV-269).
//!
//! Le nom est l'étiquette du pas, celle que [`Editor::undo`] rendrait :
//! l'opération qui l'a posé, jamais l'inverse que le retour jouerait.

use crate::editor::Editor;
use crate::editor::kind::EditKind;

use super::History;

impl History {
    /// Combien d'opérations sont encore à défaire : ce que `undo`
    /// appliquerait, l'une après l'autre, avant de refuser.
    ///
    /// C'est le rang de l'état courant dans ce que l'historique garde, et
    /// non le nombre d'opérations faites depuis l'ouverture : la
    /// profondeur est bornée, et défaire recule ce rang sans rien perdre
    /// de ce qui se refait.
    pub(crate) fn position(&self) -> usize {
        self.done.len()
    }

    /// Combien d'opérations sont encore à refaire : ce que `redo`
    /// appliquerait, l'une après l'autre, avant de refuser.
    ///
    /// Zéro sur un historique qu'aucun `undo` n'a fait reculer ; une
    /// commande nouvelle le ramène à zéro, ce qui pouvait se refaire ne
    /// s'accordant plus avec l'état.
    pub(crate) fn redo_position(&self) -> usize {
        self.undone.len()
    }

    /// L'étiquette du pas que `undo` prendrait : le dernier fait.
    pub(crate) fn next_undo(&self) -> Option<EditKind> {
        self.done.back().map(|step| step.kind)
    }

    /// L'étiquette du pas que `redo` prendrait : le dernier défait.
    pub(crate) fn next_redo(&self) -> Option<EditKind> {
        self.undone.last().map(|step| step.kind)
    }

    /// Combien d'écritures la timeline a reçues de cet historique.
    pub(crate) const fn revision(&self) -> u64 {
        self.revision
    }
}

impl Editor {
    /// Combien d'opérations sont encore à défaire.
    ///
    /// Le rang de l'état courant dans l'historique : zéro sur une timeline
    /// qu'aucune opération n'a touchée, ou dont tout a été défait. Chaque
    /// opération qui écrit l'augmente de un, chaque `undo` le diminue de
    /// un, et `redo` le rend. Il ne grandit pas au-delà de la profondeur
    /// donnée à [`Editor::new`] : la plus ancienne opération est alors
    /// oubliée, et le rang reste à la profondeur.
    #[must_use]
    pub fn history_position(&self) -> usize {
        self.history.position()
    }

    /// Combien d'opérations sont encore à refaire.
    ///
    /// Zéro sur un historique qu'aucun [`Editor::undo`] n'a fait reculer.
    /// Chaque `undo` l'augmente de un, chaque `redo` le diminue de un, et
    /// une opération qui écrit le ramène à zéro : ce qui pouvait se refaire
    /// ne s'accorde plus avec l'état.
    #[must_use]
    pub fn redo_position(&self) -> usize {
        self.history.redo_position()
    }

    /// L'opération que le prochain [`Editor::undo`] défera, sans la
    /// défaire : ce qu'il rendrait, ou `None` s'il refuserait.
    ///
    /// `None` exactement quand [`Editor::history_position`] vaut zéro. Au
    /// palier de la profondeur, une écriture laisse le rang où il est ;
    /// ce nom-ci, lui, devient celui de l'écriture.
    #[must_use]
    pub fn next_undo(&self) -> Option<EditKind> {
        self.history.next_undo()
    }

    /// L'opération que le prochain [`Editor::redo`] refera, sans la
    /// refaire : ce qu'il rendrait, ou `None` s'il refuserait.
    ///
    /// `None` exactement quand [`Editor::redo_position`] vaut zéro. Après
    /// un `undo`, c'est l'opération défaite, sous son propre nom : défaire
    /// un [`Editor::add_track`] laisse [`EditKind::AddTrack`] à refaire, non
    /// [`EditKind::RemoveTrack`].
    #[must_use]
    pub fn next_redo(&self) -> Option<EditKind> {
        self.history.next_redo()
    }

    /// Ce qui avance à chaque écriture de la timeline : chaque opération
    /// qui écrit, chaque [`Editor::undo`], chaque [`Editor::redo`].
    ///
    /// Rien d'autre ne la fait avancer — ni une opération refusée, ni une
    /// qui n'écrit rien, ni un identifiant tiré par [`Editor::fresh`] —, et
    /// elle ne recule jamais : deux lectures égales disent qu'aucune
    /// écriture n'a eu lieu entre elles, deux lectures différentes qu'il y
    /// en a eu au moins une. Elle ne dit ni laquelle, ni combien.
    ///
    /// Un identifiant tiré n'avance que le générateur, qu'aucune piste,
    /// aucun clip ni aucune autre lecture du montage ne montre ; mais la
    /// forme sérialisée de la timeline le porte (`ids`). Une opération
    /// refusée après avoir tiré le sien laisse donc la révision et change
    /// cette forme : qui la compare octet pour octet voit un changement que
    /// la révision ne dit pas.
    ///
    /// Ce n'est pas un rang : au palier de la profondeur,
    /// [`Editor::history_position`] ne bouge pas sous une écriture, et un
    /// retour suivi d'une écriture de même nature le rend, avec
    /// [`Editor::next_undo`], tel qu'il était, sur une autre timeline. La
    /// révision avance dans les deux cas.
    ///
    /// Zéro sur un éditeur neuf : elle se compare à elle-même, pour un même
    /// éditeur, jamais d'un éditeur à l'autre.
    #[must_use]
    pub const fn revision(&self) -> u64 {
        self.history.revision()
    }
}
