//! L'historique : ce qui a été fait, ce qui a été défait, et jusqu'où
//! remonter.
//!
//! Deux piles d'inverses. `done` garde, pour chaque commande exécutée, la
//! commande qui l'annule ; `undone` garde, pour chaque commande défaite,
//! celle qui la refait. Défaire applique le dernier inverse de `done` et
//! pousse ce qu'il rend sur `undone` ; refaire fait le chemin inverse. Une
//! pile porte des [`Step`] : l'inverse, et l'étiquette de l'opération qui
//! l'a posé ([`EditKind`]), que l'inverse ne saurait pas dire. Elle est
//! recopiée au passage d'une pile à l'autre — défaire puis refaire un
//! `insert` nomme deux fois `insert`. Une
//! commande nouvelle vide `undone` : ce qui pouvait se refaire ne
//! s'accorde plus avec l'état. `done` est bornée par `limit` : au-delà, le
//! plus ancien inverse est oublié, et l'on ne remonte plus jusque-là — une
//! file, pour que l'oubli du plus ancien coûte autant que la pose du plus
//! récent. Une commande qui refuse n'écrit rien, dans la timeline comme
//! ici : un refus ne ferme pas ce qui pouvait se refaire.
//!
//! Chaque écriture de la timeline par l'historique — une commande qui
//! pose un pas, un retour, une reprise — fait avancer la révision, et rien
//! d'autre ne la fait avancer : c'est ce qu'un rang ne sait pas dire, lui
//! qui reste au palier de la profondeur et revient à la même valeur après
//! un retour suivi d'une écriture de même nature.
//!
//! Ce fichier parcourt les piles ; ce qui se lit sans les parcourir — les
//! deux rangs, l'étiquette du pas au sommet de chacune, la révision — est
//! dans `rank`.

use std::collections::VecDeque;
use std::fmt;
use std::num::NonZeroUsize;

use crate::editor::Editor;
use crate::editor::command::{Command, Inverse};
use crate::editor::kind::EditKind;
use crate::error::{Error, HistoryError};
use crate::timeline::Timeline;

mod annex;
mod batch;
mod rank;
#[cfg(test)]
mod tests;

/// Un pas d'historique : de quoi revenir en arrière, et le nom de
/// l'opération que cela défait.
struct Step {
    kind: EditKind,
    inverse: Inverse,
}

/// Les pas de ce qui a été fait, ceux de ce qui a été défait, la
/// profondeur gardée, et combien de fois la timeline a été écrite.
pub(crate) struct History {
    done: VecDeque<Step>,
    undone: Vec<Step>,
    limit: NonZeroUsize,
    revision: u64,
}

impl History {
    /// Historique vide, qui remonte jusqu'à `limit` commandes.
    pub(crate) fn new(limit: NonZeroUsize) -> Self {
        Self {
            done: VecDeque::new(),
            undone: Vec::new(),
            limit,
            revision: 0,
        }
    }

    /// Applique `command` à `timeline` et rend ce qu'elle rend ; si elle a
    /// écrit, garde de quoi la défaire sous l'étiquette `kind`, et ce qui
    /// pouvait se refaire ne le peut plus.
    ///
    /// C'est l'appelant qui nomme : il *est* l'opération, là où l'inverse
    /// qu'elle rend ne l'est pas. Une commande qui n'écrit rien — un écart
    /// nul, un retrait de ce qui n'était pas là — ne pose pas de pas, et
    /// son étiquette est perdue avec l'inverse absent.
    ///
    /// # Errors
    ///
    /// Ce que la commande refuse ; rien n'est écrit, ni gardé, sur refus.
    pub(crate) fn execute<C: Command>(
        &mut self,
        timeline: &mut Timeline,
        command: &C,
        kind: EditKind,
    ) -> Result<C::Output, Error> {
        let (output, inverse) = command.apply(timeline)?;
        if let Some(inverse) = inverse {
            self.undone.clear();
            self.push_done(Step { kind, inverse });
            self.advance();
        }
        Ok(output)
    }

    /// Défait la dernière commande faite, garde de quoi la refaire, et rend
    /// l'étiquette de l'opération défaite.
    ///
    /// **Un inverse gardé rend toujours le sien**, et c'est ce qui fait
    /// passer le pas entier d'une pile à l'autre. Deux sortes seulement
    /// entrent dans `done` : un [`Restore`](super::command::Restore), qui
    /// rend l'instantané d'avant la remise à chaque application, et une
    /// commande que seule une écriture a fait garder, et qui réécrit donc
    /// à l'envers — tue par un [`Silent`](super::command::Silent) si elle
    /// rend quelque chose, telle quelle sinon, comme le réglage d'une
    /// piste ou la lecture d'un clip. Un `Command`
    /// futur qui romprait cela verrait son pas consommé sans rien laisser à
    /// refaire — `extend` d'un `None` ne pousse rien —, `position` reculant
    /// d'un sans que `redo_position` monte, et sans un mot.
    ///
    /// # Errors
    ///
    /// [`HistoryError::NothingToUndo`] si rien n'a été fait, ou si tout
    /// a été défait ; sinon ce que l'inverse refuse, ce qui ne se produit
    /// pas sur un inverse pris par l'historique. Rien n'est écrit sur
    /// refus, et la commande reste à défaire.
    pub(crate) fn undo(&mut self, timeline: &mut Timeline) -> Result<EditKind, Error> {
        let step = self.done.back().ok_or(HistoryError::NothingToUndo)?;
        // Copiée avant le retrait : `step` emprunte `self.done`.
        let kind = step.kind;
        let ((), redo) = step.inverse.apply(timeline)?;
        self.done.pop_back();
        self.undone
            .extend(redo.map(|inverse| Step { kind, inverse }));
        self.advance();
        Ok(kind)
    }

    /// Refait la dernière commande défaite, garde de quoi la défaire, et
    /// rend l'étiquette de l'opération refaite.
    ///
    /// L'invariant d'[`History::undo`] tient ici de même : le `if let Some`
    /// ne retombe sur rien tant qu'un inverse gardé rend le sien.
    ///
    /// # Errors
    ///
    /// [`HistoryError::NothingToRedo`] si rien n'a été défait, ou si une
    /// commande a été faite depuis ; sinon ce que la commande refuse, ce
    /// qui ne se produit pas sur une commande gardée par l'historique.
    /// Rien n'est écrit sur refus, et la commande reste à refaire.
    pub(crate) fn redo(&mut self, timeline: &mut Timeline) -> Result<EditKind, Error> {
        let step = self.undone.last().ok_or(HistoryError::NothingToRedo)?;
        let kind = step.kind;
        let ((), inverse) = step.inverse.apply(timeline)?;
        self.undone.pop();
        if let Some(inverse) = inverse {
            self.push_done(Step { kind, inverse });
        }
        self.advance();
        Ok(kind)
    }

    /// Garde `step` comme le dernier fait, en oubliant le plus ancien si la
    /// profondeur est atteinte.
    fn push_done(&mut self, step: Step) {
        if self.done.len() == self.limit.get() {
            self.done.pop_front();
        }
        self.done.push_back(step);
    }

    /// Compte une écriture de la timeline.
    ///
    /// `wrapping_add` plutôt qu'un `+`, qui paniquerait en profil de test au
    /// bout de `2^64` écritures : aucun processus ne les atteint, et un
    /// compteur ne doit jamais faire tomber l'écriture qu'il compte.
    fn advance(&mut self) {
        self.revision = self.revision.wrapping_add(1);
    }
}

impl Editor {
    /// Défait la dernière opération faite, garde de quoi la refaire, et la
    /// nomme.
    ///
    /// L'[`EditKind`] rendu est celui de l'opération **défaite**, non de
    /// l'inverse joué : défaire un [`Editor::add_track`] rend
    /// [`EditKind::AddTrack`].
    ///
    /// # Errors
    ///
    /// [`HistoryError::NothingToUndo`] si rien n'a été fait, ou si tout a
    /// été défait. Rien n'est écrit sur refus.
    pub fn undo(&mut self) -> Result<EditKind, Error> {
        self.history.undo(&mut self.timeline)
    }

    /// Refait la dernière opération défaite, à l'identique — mêmes clips,
    /// mêmes identifiants —, et la nomme.
    ///
    /// L'[`EditKind`] rendu est celui de l'opération d'origine : défaire
    /// puis refaire un `insert` le nomme deux fois `insert`.
    ///
    /// # Errors
    ///
    /// [`HistoryError::NothingToRedo`] si rien n'a été défait, ou si une
    /// opération a été faite depuis. Rien n'est écrit sur refus.
    pub fn redo(&mut self) -> Result<EditKind, Error> {
        self.history.redo(&mut self.timeline)
    }
}

impl fmt::Debug for History {
    /// Les profondeurs et la révision, pas les commandes : un inverse n'a
    /// rien à montrer qu'une timeline entière.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("History")
            .field("done", &self.done.len())
            .field("undone", &self.undone.len())
            .field("limit", &self.limit)
            .field("revision", &self.revision)
            .finish()
    }
}
