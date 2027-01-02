//! Ce que la tâche d'une extension dit à la fenêtre : où elle en est, ses
//! outils, et l'issue du dernier appel. La tâche l'écrit, la fenêtre le
//! lit à chaque image, sans jamais attendre.

use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use serde_json::{Map, Value};

use super::blocks::Block;
use crate::client::Wake;

/// Un outil qu'une extension publie.
#[derive(Clone, Debug, PartialEq)]
pub struct ToolSpec {
    /// Le nom que `tools/call` attend.
    pub name: String,
    /// Le nom montré : le titre s'il y en a un, sinon le nom.
    pub title: String,
    /// Ce que l'outil fait ; vide si l'extension n'en dit rien.
    pub description: String,
    /// Le schéma JSON de ses arguments.
    pub schema: Map<String, Value>,
    /// Les noms de ses paramètres dans l'ordre où l'extension les déclare
    /// (SV-549) : `schema` les range par nom.
    pub order: Vec<String>,
}

/// Où en est une extension.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Lancée, sa poignée de main et la liste de ses outils en cours.
    Starting,
    /// Prête à recevoir un appel.
    Ready,
    /// Un appel de cet outil est en vol.
    Calling(String),
    /// Arrêtée, pour cette raison ; elle attend d'être relancée.
    Failed(String),
}

/// L'issue d'un appel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Outcome {
    /// L'outil a répondu : son texte, et vrai s'il dit une erreur.
    Answered {
        /// Ses blocs de texte, ou son contenu structuré.
        text: String,
        /// Vrai si l'outil dit une erreur.
        error: bool,
    },
    /// L'appel a été arrêté à la demande, l'extension tuée.
    Stopped,
    /// L'appel a passé son délai, l'extension tuée.
    TimedOut,
    /// La réponse passait 1 Mio, l'extension tuée.
    TooLarge,
    /// L'extension est morte, ou a rendu autre chose qu'une réponse.
    Lost(String),
}

/// Où en est le panneau d'une extension (SV-498) : la fenêtre le demande
/// quand il est voulu, et l'issue de `panel_render` le remplit.
#[derive(Clone, Debug, Default, PartialEq)]
pub enum Drawn {
    /// À demander : jamais rendu, ou un outil vient d'être appelé, qui a
    /// pu changer ce qu'il montre.
    #[default]
    Wanted,
    /// Demandé ; la réponse est attendue.
    Asked,
    /// Ses blocs.
    Shown(Vec<Block>),
    /// Refusé : pourquoi, dit à la place des blocs.
    Refused(String),
}

/// Ce que la fenêtre lit d'une extension.
#[derive(Clone, Debug, PartialEq)]
pub struct Standing {
    /// Où elle en est.
    pub status: Status,
    /// Ses outils, tels que son dernier `tools/list` les a rendus.
    pub tools: Vec<ToolSpec>,
    /// L'outil du dernier appel fini, et son issue.
    pub last: Option<(String, Outcome)>,
    /// Son panneau, si son manifeste en déclare un.
    pub drawn: Drawn,
}

/// Le tableau partagé entre la tâche et la fenêtre, et ce qui réveille la
/// fenêtre quand il change.
#[derive(Clone)]
pub(crate) struct Board {
    report: Arc<Mutex<Standing>>,
    wake: Arc<dyn Wake>,
}

impl Board {
    /// Un tableau neuf, qui réveille par `wake`.
    pub(crate) fn new(wake: Arc<dyn Wake>) -> Self {
        let report = Standing {
            status: Status::Starting,
            tools: Vec::new(),
            last: None,
            drawn: Drawn::Wanted,
        };
        Self {
            report: Arc::new(Mutex::new(report)),
            wake,
        }
    }

    /// Ce que le tableau dit maintenant.
    pub(crate) fn read(&self) -> Standing {
        lock(&self.report).clone()
    }

    /// Change le tableau par `change`, puis réveille la fenêtre.
    pub(crate) fn write(&self, change: impl FnOnce(&mut Standing)) {
        change(&mut lock(&self.report));
        self.wake.wake();
    }
}

impl std::fmt::Debug for Board {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Board")
            .field("report", &self.read())
            .finish()
    }
}

/// Le tableau, même si une écriture a paniqué : il ne porte que ce qu'on
/// montre, que l'écriture suivante remplace.
fn lock(report: &Mutex<Standing>) -> MutexGuard<'_, Standing> {
    report.lock().unwrap_or_else(PoisonError::into_inner)
}
