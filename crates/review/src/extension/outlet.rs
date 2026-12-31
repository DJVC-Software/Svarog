//! Les connecteurs que des extensions fournissent (SV-498) : une extension
//! active dont le manifeste dit `provides = ["connector"]` se branche à
//! Diffusion comme Buffer, sa fiche tirée du manifeste, chaque méthode du
//! port un outil MCP (`plug.rs`, `wire.rs`).
//!
//! **Le processus appartient à la fenêtre** (`line.rs`) : lancé au premier
//! appel, arrêté avec la fenêtre, relancé par Recharger. Recharger refait
//! aussi la liste (SV-507) : le connecteur d'une extension activée s'y
//! ajoute, celui d'une extension désactivée s'en va, processus arrêté. Les garde-fous
//! sont ceux du port : la clé au trousseau sous `connector:<id>`, passée à
//! l'appel ; ce que la fiche ne déclare pas n'est jamais demandé.
//!
//! **L'identifiant d'un connecteur d'extension est `ext-<nom>`** : il ne
//! croise jamais celui d'un connecteur natif, et Publier sait par lui
//! qu'un post partira par une extension (confirmation du premier envoi).

mod line;
mod plug;
#[cfg(test)]
pub(crate) mod tests;
mod wire;

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use super::catalog::Found;
use super::runner::{BOUNDS, Bounds};
use super::socket::Socket;
use super::start::{Process, Start};
use crate::connector::{Capability, Card, Connector};

pub(crate) use line::Line;
pub(crate) use plug::Outlet;

/// Ce que l'identifiant d'un connecteur d'extension porte devant le nom.
pub(crate) const PREFIX: &str = "ext-";

/// Les bornes d'un connecteur : celles de l'ADR 0019, sauf l'appel, qui
/// tient deux minutes. Une relève attend tous les connecteurs : une
/// extension figée ne doit pas la tenir dix minutes.
pub(crate) const OUTLET_BOUNDS: Bounds = Bounds {
    call: Duration::from_secs(120),
    ..BOUNDS
};

/// Vrai si le connecteur `id` vient d'une extension.
pub(crate) fn is_outlet(id: &str) -> bool {
    id.starts_with(PREFIX)
}

/// Les connecteurs des extensions actives, et de quoi les relancer.
#[derive(Clone, Default)]
pub struct Outlets {
    plugged: Vec<(Arc<dyn Connector>, Arc<dyn Reload>)>,
    /// Où va la sortie d'erreur de chaque extension.
    journals: PathBuf,
}

impl fmt::Debug for Outlets {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let ids = self
            .plugged
            .iter()
            .map(|(connector, _)| connector.card().id);
        f.debug_list().entries(ids).finish()
    }
}

/// Ce que Recharger demande à une ligne : se relancer, ou s'arrêter.
trait Reload: Send + Sync {
    fn reload(&self);
    fn stop(&self);
}

impl<S: Start> Reload for Line<S> {
    fn reload(&self) {
        Line::reload(self);
    }

    fn stop(&self) {
        Line::stop(self);
    }
}

impl Outlets {
    /// Les connecteurs des extensions de `actives` qui en fournissent un,
    /// leur sortie d'erreur dans `journals/<nom>-connecteur.log`. Rien
    /// n'est lancé avant le premier appel.
    #[must_use]
    pub fn new(actives: &[Found], journals: &Path) -> Self {
        let mut outlets = Self {
            plugged: Vec::new(),
            journals: journals.to_path_buf(),
        };
        for found in actives {
            let Ok(manifest) = &found.manifest else {
                continue;
            };
            let Some(socket) = &manifest.connector else {
                continue;
            };
            let process = Process {
                command: manifest.command.clone(),
                dir: found.dir.clone(),
                journal: journals.join(format!("{}-connecteur.log", manifest.name)),
            };
            outlets.add(card(&manifest.name, socket), process, OUTLET_BOUNDS);
        }
        outlets
    }

    /// Ajoute le connecteur `card`, son processus lancé par `start`.
    pub(crate) fn add<S: Start>(&mut self, card: Card, start: S, bounds: Bounds) {
        let line = Arc::new(Line::new(start, bounds));
        let outlet = Outlet {
            card,
            line: Arc::clone(&line),
        };
        self.plugged.push((Arc::new(outlet), line));
    }

    /// Le prochain appel de chaque connecteur relance son extension, son
    /// code relu.
    pub(crate) fn reload(&self) {
        for (_, line) in &self.plugged {
            line.reload();
        }
    }

    /// Les connecteurs refaits sur `actives`, que Recharger vient de
    /// relire (SV-507) : celui d'une extension restée active garde sa
    /// ligne, relancée au prochain appel ; celui d'une extension activée
    /// s'ajoute ; celui d'une extension désactivée s'en va, son processus
    /// arrêté.
    pub fn refit(&mut self, actives: &[Found]) {
        let fresh = Self::new(actives, &self.journals);
        let wanted = fresh.ids();
        self.plugged.retain(|(connector, line)| {
            let kept = wanted.contains(&connector.card().id);
            if !kept {
                line.stop();
            }
            kept
        });
        self.reload();
        let known = self.ids();
        let added = fresh.plugged.into_iter();
        let added = added.filter(|(connector, _)| !known.contains(&connector.card().id));
        self.plugged.extend(added);
    }

    /// Les identifiants des connecteurs.
    fn ids(&self) -> Vec<String> {
        let ids = self.plugged.iter();
        ids.map(|(connector, _)| connector.card().id).collect()
    }

    /// Les connecteurs, à brancher au relais de Diffusion.
    pub(crate) fn connectors(&self) -> impl Iterator<Item = Arc<dyn Connector>> + '_ {
        self.plugged
            .iter()
            .map(|(connector, _)| Arc::clone(connector))
    }
}

/// La fiche du connecteur de l'extension `name`, tirée de `socket`.
pub(crate) fn card(name: &str, socket: &Socket) -> Card {
    let named = |written: &str| {
        Capability::ALL
            .into_iter()
            .zip(super::socket::CAPABILITIES)
            .find(|(_, name)| *name == written)
            .map(|(capability, _)| capability)
    };
    let can = socket
        .can
        .iter()
        .filter_map(|written| named(written))
        .collect();
    let why = socket
        .why
        .iter()
        .filter_map(|(written, said)| Some((named(written)?, said.clone())))
        .collect();
    Card {
        id: format!("{PREFIX}{name}"),
        name: socket.name.clone(),
        glyph: (socket.glyph, socket.color),
        key_page: socket.key_page.clone(),
        key_hint: socket.key_hint.clone(),
        can,
        why,
        ..Card::default()
    }
}
