//! Les extensions actives d'un projet ouvert, vues de la fenêtre : une
//! tâche chacune sur le runtime du client, et de quoi leur parler sans
//! jamais attendre (ADR 0019).
//!
//! **Elles vivent autant que le banc** : lâché — la fenêtre ferme son
//! projet ou part —, chaque file d'ordres se ferme, chaque tâche finit, et
//! le processus qu'elle tient est tué (`start.rs`). L'arrêt du runtime, à
//! la sortie, lâche ces tâches de même.
//!
//! **Recharger les relance toutes** (SV-498) : l'ancien banc tombe, ce qui
//! tue chaque processus, puis les extensions actives du moment repartent
//! de leur dossier. Une extension dont le code a changé reprend ainsi son
//! nouveau code, et ses nouveaux outils, sans que la fenêtre se relance.

use std::path::{Path, PathBuf};
use std::sync::Arc;

use tokio::runtime::Handle;
use tokio::sync::mpsc::{self, UnboundedSender};

use super::blocks::RENDER;
use super::board::{Board, Drawn, Standing, Status};
use super::catalog::Found;
use super::manifest::Manifest;
use super::offers::Offers;
use super::runner::{self, BOUNDS, Bounds, Order};
use super::session::{Here, Request, Session};
use super::start::{Process, Start};
use crate::client::Wake;

/// Une extension lancée.
#[derive(Debug)]
struct Mounted {
    manifest: Manifest,
    orders: UnboundedSender<Order>,
    board: Board,
}

/// Les extensions actives du projet ouvert, et de quoi les relancer.
pub struct Bench {
    mounted: Vec<Mounted>,
    session: Session,
    runtime: Handle,
    wake: Arc<dyn Wake>,
    bounds: Bounds,
    /// Où va la sortie d'erreur de chaque extension.
    journals: PathBuf,
    /// Les effets que les extensions actives offrent aux clips (SV-510),
    /// qu'elles tournent ou non : une extension d'effets ne lance rien.
    pub(crate) offers: Offers,
}

impl std::fmt::Debug for Bench {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Bench")
            .field("mounted", &self.mounted)
            .field("session", &self.session)
            .finish_non_exhaustive()
    }
}

impl Bench {
    /// Lance sur `runtime` chaque extension valide de `actives`, sa sortie
    /// d'erreur dans `journals/<nom>.log` ; chacune montera par `session`,
    /// et réveillera la fenêtre par `wake`.
    pub fn start(
        runtime: &Handle,
        actives: Vec<Found>,
        journals: &Path,
        (session, wake): (Session, Arc<dyn Wake>),
    ) -> Self {
        let offers = Offers::of(&actives);
        let starts = processes(actives, journals);
        let mut bench = Self::mount(runtime, starts, (session, wake), BOUNDS);
        journals.clone_into(&mut bench.journals);
        bench.offers = offers;
        bench
    }

    /// Lance chaque extension de `starts`, aux bornes `bounds`.
    pub(crate) fn mount<S: Start>(
        runtime: &Handle,
        starts: Vec<(Manifest, S)>,
        (session, wake): (Session, Arc<dyn Wake>),
        bounds: Bounds,
    ) -> Self {
        let mut bench = Self {
            mounted: Vec::new(),
            session,
            runtime: runtime.clone(),
            wake,
            bounds,
            journals: PathBuf::new(),
            offers: Offers::default(),
        };
        bench.remount(starts);
        bench
    }

    /// Relance les extensions : celles qui tournent sont tuées, puis
    /// chaque extension valide de `actives` repart de son dossier, son
    /// code relu.
    pub fn reload(&mut self, actives: Vec<Found>) {
        let starts = processes(actives, &self.journals);
        self.remount(starts);
    }

    /// Remplace les extensions lancées par celles de `starts`. Les
    /// anciennes tombent d'abord : leurs files se ferment, et chaque tâche
    /// tue son processus en finissant.
    pub(crate) fn remount<S: Start>(&mut self, starts: Vec<(Manifest, S)>) {
        self.mounted.clear();
        self.mounted = starts
            .into_iter()
            .map(|(manifest, start)| {
                let (orders, queued) = mpsc::unbounded_channel();
                let board = Board::new(Arc::clone(&self.wake));
                let task = runner::run(start, queued, board.clone(), self.bounds);
                self.runtime.spawn(task);
                Mounted {
                    manifest,
                    orders,
                    board,
                }
            })
            .collect();
    }

    /// Chaque extension, et ce qu'elle dit maintenant.
    #[must_use]
    pub fn reports(&self) -> Vec<(&Manifest, Standing)> {
        self.mounted
            .iter()
            .map(|mounted| (&mounted.manifest, mounted.board.read()))
            .collect()
    }

    /// Demande `request` à l'extension de rang `index`, l'objet `svarog`
    /// ajouté pour `here`.
    ///
    /// L'appel se lit en vol dès maintenant : la fenêtre n'en envoie pas
    /// d'autre avant sa fin, que la tâche ignorerait.
    pub fn call(&self, index: usize, request: Request, here: &Here) {
        let Some(mounted) = self.mounted.get(index) else {
            return;
        };
        mounted.board.write(|report| {
            report.status = Status::Calling(request.tool.clone());
            if request.tool == RENDER {
                report.drawn = Drawn::Asked;
            }
        });
        let sealed = self.session.sealed(request.arguments, here);
        self.order(index, Order::Call(request.tool, sealed));
    }

    /// Arrête l'appel en vol de l'extension de rang `index`, ou relance
    /// celle qui s'est arrêtée.
    pub fn stop_or_restart(&self, index: usize, restart: bool) {
        self.order(index, if restart { Order::Restart } else { Order::Stop });
    }

    fn order(&self, index: usize, order: Order) {
        if let Some(mounted) = self.mounted.get(index) {
            // Une file fermée est une tâche finie : il n'y a plus personne
            // à qui le dire.
            let _ = mounted.orders.send(order);
        }
    }
}

/// Les processus des extensions valides de `actives` qui fournissent des
/// outils ou un panneau au montage, leur sortie d'erreur sous `journals`. Celles qui ne
/// fournissent qu'un connecteur n'ont rien à faire dans un projet
/// (`outlet.rs`).
fn processes(actives: Vec<Found>, journals: &Path) -> Vec<(Manifest, Process)> {
    actives
        .into_iter()
        .filter_map(|found| {
            let manifest = found
                .manifest
                .ok()
                .filter(|manifest| manifest.tools || manifest.pane.is_some())?;
            let process = Process {
                command: manifest.command.clone(),
                dir: found.dir,
                journal: journals.join(format!("{}.log", manifest.name)),
            };
            Some((manifest, process))
        })
        .collect()
}
