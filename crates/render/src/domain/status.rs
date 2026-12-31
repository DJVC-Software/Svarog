//! Où en est un rendu soumis à la file (SV-080), et ce qu'une entrée de
//! sa liste en dit.
//!
//! Cinq états et pas six : l'agent MCP les lira en `snake_case`
//! (ADR 0007), et un état de plus devrait y être nommé avant d'exister
//! ici.

use super::outcome::{RenderId, RenderResult};
use super::progress::Progress;
use crate::domain::Error;

/// Où en est un rendu que la file connaît.
///
/// Chaque état porte ce que l'appelant lira : la progression telle que
/// l'adaptateur l'a mesurée, l'issue entière d'un rendu réussi, l'erreur
/// typée d'un rendu en échec.
#[derive(Debug, Clone)]
pub enum RenderStatus {
    /// Soumis, pas encore pris : aucun processus, rien sur le disque.
    Queued,
    /// Pris par un fil de la file. `None` tant qu'aucun bloc n'est
    /// arrivé : l'adaptateur compile et écrit ses scripts avant de
    /// lancer ffmpeg, qui ne mesure ensuite que toutes les deux
    /// dixièmes de seconde. Un bloc à zéro serait une mesure inventée.
    Running(Option<Progress>),
    /// Fini : le fichier écrit, la durée rendue, et le temps qu'il a
    /// fallu — ce qui se compare au budget de docs/INGENIERIE.md § 4.2.
    Done(RenderResult),
    /// Échoué, sous la variante que le moteur a nommée.
    Failed(Error),
    /// Arrêté à la demande, que le rendu ait tourné ou non. Distinct de
    /// [`Failed`](Self::Failed) : la CLI (SV-172) sort en 4 quand on
    /// l'interrompt et en 3 quand elle échoue.
    Cancelled,
}

impl RenderStatus {
    /// `true` quand plus rien ne changera cet état.
    pub(crate) const fn is_terminal(&self) -> bool {
        matches!(self, Self::Done(_) | Self::Failed(_) | Self::Cancelled)
    }

    /// Le nom de l'état, en `snake_case` (ADR 0007).
    ///
    /// Ici et nulle part ailleurs : le domaine possède ses états, donc
    /// leurs noms. Le journal de la file en écrit trois et l'outil MCP
    /// `render_status` (SV-152) rend les cinq à l'agent ; deux lecteurs,
    /// une seule table. Public pour cela : `pub(crate)` obligeait le
    /// serveur à réécrire le `match` ailleurs, donc à tenir la seconde
    /// table que cette phrase refuse.
    #[must_use]
    pub const fn name(&self) -> &'static str {
        match self {
            Self::Queued => "queued",
            Self::Running(_) => "running",
            Self::Done(_) => "done",
            Self::Failed(_) => "failed",
            Self::Cancelled => "cancelled",
        }
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::path::PathBuf;
    use std::time::Duration;

    use svarog_timeline::Timecode;

    use super::*;

    /// Les noms sont un contrat d'interface, pas un détail : l'agent MCP
    /// comparera ces chaînes-là. Les écrire ici en clair est le seul
    /// moyen qu'un renommage se voie.
    #[test]
    fn every_state_is_named_in_snake_case() -> Result<(), Box<dyn StdError>> {
        let done = RenderResult {
            path: PathBuf::from("final.mp4"),
            duration: Timecode::new(5, 1)?,
            elapsed: Duration::from_millis(1),
        };
        let named = [
            (RenderStatus::Queued, "queued"),
            (RenderStatus::Running(None), "running"),
            (RenderStatus::Done(done), "done"),
            (RenderStatus::Failed(Error::EmptyGraph), "failed"),
            (RenderStatus::Cancelled, "cancelled"),
        ];
        for (status, name) in named {
            assert_eq!(status.name(), name);
        }
        Ok(())
    }
}

/// Un rendu de la liste de la file : son nom et son état.
///
/// Un type nommé plutôt qu'une paire (docs/INGENIERIE.md § 3.4) : c'est
/// ce que le serveur MCP paginera (SV-152).
#[derive(Debug, Clone)]
pub struct RenderEntry {
    /// Le nom du rendu, celui que la file a donné à la soumission.
    pub id: RenderId,
    /// Son état à l'instant où la liste a été prise.
    pub status: RenderStatus,
}
