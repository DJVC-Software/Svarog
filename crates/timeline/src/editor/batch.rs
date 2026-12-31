//! Un lot : des opérations quelconques de l'éditeur, jouées dans l'ordre,
//! tout ou rien, en un seul pas d'historique (SV-403).
//!
//! Les gestes de SV-274 jouent plusieurs opérations d'une seule sorte ; un
//! lot en joue de toutes sortes — coller plusieurs clips, c'est plusieurs
//! écrasements, et en déplacer plusieurs, plusieurs déplacements. Chaque
//! opération est une méthode de l'éditeur, qui juge sur l'état que les
//! précédentes ont laissé et pousse son pas comme d'habitude, mais dans un
//! historique provisoire (`history/batch.rs`) : le vrai ne voit que le pas
//! replié, ou rien.
//!
//! **Ce qu'une opération crée, les suivantes le peuvent nommer** dans le
//! domaine : la fermeture d'une opération lit l'éditeur. C'est à
//! l'appelant de l'écrire ainsi s'il le veut ; l'outil MCP ne le fait pas,
//! ses opérations étant lues avant de se jouer.

use crate::editor::Editor;
use crate::editor::history::History;
use crate::editor::kind::EditKind;
use crate::error::Error;

/// Le refus d'une opération d'un lot : son rang, compté depuis zéro dans
/// l'ordre où le lot les donne, et ce que le domaine en a dit.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
#[error("opération {index} du lot refusée : {source}")]
pub struct BatchRefusal {
    /// Rang de l'opération refusée.
    pub index: usize,
    /// Le refus de l'opération.
    pub source: Error,
}

impl Editor {
    /// Joue `edits` dans l'ordre, chacune sur l'état que les précédentes
    /// ont laissé, et rend ce que chacune a rendu ; un seul pas
    /// d'historique, [`EditKind::Batch`], qu'un retour défait entier et
    /// qu'une reprise refait à l'identique.
    ///
    /// Un lot dont aucune opération n'écrit ne pose pas de pas et ne ferme
    /// pas ce qui pouvait se refaire, comme une opération seule qui
    /// n'écrit rien. Un lot vide est de ceux-là.
    ///
    /// Une opération ne doit pas défaire ni refaire : elle le ferait dans
    /// l'historique du lot, jamais au-delà de son début.
    ///
    /// # Errors
    ///
    /// [`BatchRefusal`] au premier refus, qui nomme son rang : ce que les
    /// précédentes avaient écrit est défait, et rien n'est gardé — ni pas
    /// posé, ni ce qui se refaisait fermé. Seul le générateur d'identifiants
    /// garde trace du lot refusé, comme partout.
    pub fn batch<T, F>(
        &mut self,
        edits: impl IntoIterator<Item = F>,
    ) -> Result<Vec<T>, BatchRefusal>
    where
        F: FnOnce(&mut Self) -> Result<T, Error>,
    {
        self.batch_as(EditKind::Batch, edits)
    }

    /// [`Editor::batch`] dont le pas porte l'étiquette `kind` : un geste
    /// du domaine fait de plusieurs opérations (SV-428, `ramp.rs`).
    ///
    /// # Errors
    ///
    /// Comme [`Editor::batch`].
    pub(crate) fn batch_as<T, F>(
        &mut self,
        kind: EditKind,
        edits: impl IntoIterator<Item = F>,
    ) -> Result<Vec<T>, BatchRefusal>
    where
        F: FnOnce(&mut Self) -> Result<T, Error>,
    {
        let outer = std::mem::replace(&mut self.history, History::provisional());
        let played = self.play(edits);
        let inner = std::mem::replace(&mut self.history, outer);
        match played {
            Ok(outputs) => {
                self.history.fold(inner, kind);
                Ok(outputs)
            }
            Err(refusal) => {
                inner
                    .roll_back(&mut self.timeline)
                    .map_err(|source| BatchRefusal {
                        index: refusal.index,
                        source,
                    })?;
                Err(refusal)
            }
        }
    }

    /// Joue `edits` dans l'ordre et s'arrête au premier refus, sans rien
    /// défaire.
    fn play<T, F>(&mut self, edits: impl IntoIterator<Item = F>) -> Result<Vec<T>, BatchRefusal>
    where
        F: FnOnce(&mut Self) -> Result<T, Error>,
    {
        edits
            .into_iter()
            .enumerate()
            .map(|(index, edit)| edit(self).map_err(|source| BatchRefusal { index, source }))
            .collect()
    }
}

#[cfg(test)]
mod tests;
