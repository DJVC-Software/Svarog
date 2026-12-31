//! Comment un rendu lancé se nomme, et ce qu'il laisse quand il a fini.

use std::path::PathBuf;
use std::time::Duration;

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

/// Rendu soumis, désigné par un `u64` sous un type distinct
/// (docs/INGENIERIE.md § 3.4).
///
/// C'est la file (SV-080) qui le donne, à la soumission, avant que rien
/// ne soit lancé : une tâche annulée sans avoir tourné a besoin d'un nom.
/// L'adaptateur le reçoit avec la tâche ([`Launch::id`](crate::Launch))
/// et le porte au journal et au dossier provisoire, sans en forger — un
/// seul espace d'identifiants, donc une ligne de journal qui nomme le
/// rendu que l'appelant connaît. Un identifiant ne vaut que le temps du
/// processus : la file ne survit pas au redémarrage. Le champ ne s'ouvre
/// qu'au crate, où l'adaptateur et la file vivent, comme pour les
/// identifiants de `timeline`. Sérialisé comme l'entier qu'il enveloppe,
/// ce que le serveur MCP lit.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Serialize, Deserialize)]
#[serde(transparent)]
pub struct RenderId(pub(crate) u64);

/// Ce qu'un rendu terminé a laissé.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RenderResult {
    /// Fichier écrit : celui de la sortie demandée.
    pub path: PathBuf,
    /// Durée rendue : celle de l'intervalle demandé, ou de la timeline.
    pub duration: Timecode,
    /// Temps qu'il a fallu, sur l'horloge du poste : c'est ce qui se
    /// compare au budget de rendu (docs/INGENIERIE.md § 4.2).
    pub elapsed: Duration,
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    #[test]
    fn an_identifier_is_written_as_its_integer_and_round_trips() -> TestResult {
        let id = RenderId(7);
        let json = serde_json::to_string(&id)?;
        assert_eq!(json, "7");
        assert_eq!(serde_json::from_str::<RenderId>(&json)?, id);
        assert!(RenderId(2) < RenderId(10), "l'ordre est celui du lancement");
        Ok(())
    }
}
