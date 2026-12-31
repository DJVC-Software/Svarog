//! Les délais limites des appels d'outil (SV-493).
//!
//! Un appel d'outil répond toujours : par son résultat, par son refus, ou,
//! passé son délai, par le refus `timeout`. Le 25/12, un `project_open`
//! n'a jamais répondu, et le client l'a attendu un quart d'heure sans rien
//! apprendre. Le délai ne tue rien — un fil qui ne rend pas la main ne se
//! tue pas —, il cesse d'attendre et le dit.
//!
//! Deux délais. Celui de `project_open` est court : une ouverture lit un
//! fichier et sonde l'existence de ses médias, ce qui se compte en
//! millisecondes, et l'agent ne peut rien faire tant qu'elle n'a pas
//! répondu. Celui des autres appels est large : un import encode, une
//! synthèse attend un service distant, un contrôle de mix rend le son, et
//! aucun ne doit être coupé pour avoir été long. Les outils qui rendent la
//! main par un suivi — `render_start`, suivi par `render_status` —
//! répondent dès la mise en file et ne s'en approchent pas.

use std::time::Duration;

/// Le délai de `project_open`, lecture du fichier comprise.
const OPEN: Duration = Duration::from_secs(60);

/// Le délai de tout autre appel.
const CALL: Duration = Duration::from_secs(600);

/// Ce que l'attente générale de `project_open` laisse à la sienne au-delà
/// de son délai : c'est l'ouverture qui rend le verrou du projet à
/// l'expiration (`tools/project/opening.rs`), et sa réponse doit être
/// celle que l'agent lit.
const GRACE: Duration = Duration::from_secs(5);

/// Le nom de l'outil dont le délai est celui de l'ouverture.
const OPEN_TOOL: &str = "project_open";

/// Les délais limites que le serveur tient.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Deadlines {
    /// Le délai de `project_open`, au-delà duquel le verrou du projet est
    /// rendu et `timeout` répond.
    pub open: Duration,
    /// Le délai de tout autre appel d'outil.
    pub call: Duration,
}

impl Default for Deadlines {
    fn default() -> Self {
        Self {
            open: OPEN,
            call: CALL,
        }
    }
}

impl Deadlines {
    /// Ce que l'appel de `tool` est attendu, au plus, à la frontière du
    /// serveur.
    pub(crate) fn of(&self, tool: &str) -> Duration {
        if tool == OPEN_TOOL {
            self.open.saturating_add(GRACE)
        } else {
            self.call
        }
    }
}
