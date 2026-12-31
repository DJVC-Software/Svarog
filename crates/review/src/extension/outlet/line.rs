//! Le processus d'un connecteur d'extension (SV-498) : lancé au premier
//! appel dont Diffusion a besoin, gardé pour les suivants, relancé après
//! Recharger ou après sa mort.
//!
//! **Il appartient à la fenêtre, pas au projet** : Diffusion relève et
//! publie sans projet ouvert. Une extension qui fournit aussi des outils
//! au montage a là un second processus, celui du projet (`bench.rs`).
//!
//! **Un appel à la fois**, comme dans l'onglet Extensions : le verrou est
//! tenu pendant l'appel, et les suivants attendent leur tour.
//!
//! **Recharger ne bloque pas la fenêtre** : il change la génération, et
//! le prochain appel, voyant un processus d'une génération passée, le tue
//! et en lance un neuf. Un appel en vol finit sur l'ancien code.
//!
//! **Une extension désactivée s'arrête** (SV-507) : Recharger retire sa
//! ligne, qui tue son processus s'il est libre, sinon à la fin de l'appel
//! en vol, et ne relance plus rien.

use std::any::Any;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};

use rmcp::model::{CallToolRequestParams, CallToolResult};
use rmcp::service::{RoleClient, RunningService, ServiceError};
use serde_json::{Map, Value};

use crate::extension::bounded::Bounded;
use crate::extension::runner::{Bounds, Quiet, handshake};
use crate::extension::start::{Pipe, Start};

/// Pourquoi un appel n'a pas de réponse.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Lost {
    /// L'extension ne démarre pas, ne répond pas, ou est morte.
    Gone(String),
    /// L'extension a répondu par une erreur de protocole : outil inconnu,
    /// arguments refusés.
    Said(String),
}

/// Une extension lancée, sa poignée de main passée.
struct Live {
    running: RunningService<RoleClient, Quiet>,
    /// Lâché, le processus est tué.
    _keep: Box<dyn Any + Send>,
    over: Arc<AtomicBool>,
    generation: u64,
}

/// Le processus d'un connecteur, à lancer quand on l'appelle.
pub(crate) struct Line<S: Start> {
    start: Mutex<S>,
    live: tokio::sync::Mutex<Option<Live>>,
    generation: AtomicU64,
    /// Vrai une fois l'extension désactivée : plus aucun lancement.
    retired: AtomicBool,
    bounds: Bounds,
}

impl<S: Start> Line<S> {
    /// Une ligne qui lancera par `start`, aux bornes `bounds`.
    pub(crate) fn new(start: S, bounds: Bounds) -> Self {
        Self {
            start: Mutex::new(start),
            live: tokio::sync::Mutex::new(None),
            generation: AtomicU64::new(0),
            retired: AtomicBool::new(false),
            bounds,
        }
    }

    /// Le prochain appel relancera l'extension, son code relu.
    pub(crate) fn reload(&self) {
        self.generation.fetch_add(1, Ordering::AcqRel);
    }

    /// Arrête l'extension pour de bon : son processus tombe tout de suite
    /// s'il est libre, à la fin de l'appel en vol sinon.
    pub(crate) fn stop(&self) {
        self.retired.store(true, Ordering::Release);
        if let Ok(mut live) = self.live.try_lock() {
            live.take();
        }
    }

    /// Range `kept` pour le prochain appel, sauf si l'extension a été
    /// arrêtée pendant celui-ci : il tombe alors, et son processus avec.
    fn keep(&self, live: &mut Option<Live>, kept: Live) {
        if !self.retired.load(Ordering::Acquire) {
            *live = Some(kept);
        }
    }

    /// Appelle `tool` avec `arguments`, l'extension lancée s'il le faut.
    pub(crate) async fn call(
        &self,
        tool: &str,
        arguments: Map<String, Value>,
    ) -> Result<CallToolResult, Lost> {
        let mut live = self.live.lock().await;
        if self.retired.load(Ordering::Acquire) {
            live.take();
            return Err(Lost::Gone("extension désactivée".into()));
        }
        let current = self.generation.load(Ordering::Acquire);
        // L'ancien processus tombe avant que le neuf ne parte.
        let kept = match live.take() {
            Some(kept) if kept.generation == current && !kept.running.is_closed() => kept,
            _ => self.open(current).await?,
        };
        let params = CallToolRequestParams::new(tool.to_owned()).with_arguments(arguments);
        let called = tokio::time::timeout(self.bounds.call, kept.running.call_tool(params)).await;
        let reason = match called {
            Ok(Ok(result)) => {
                self.keep(&mut live, kept);
                return Ok(result);
            }
            Ok(Err(ServiceError::McpError(error))) => {
                self.keep(&mut live, kept);
                return Err(Lost::Said(error.message.into()));
            }
            Err(_) => format!("plus de {} s sans réponse", self.bounds.call.as_secs()),
            Ok(Err(_)) if kept.over.load(Ordering::Acquire) => {
                "réponse de plus de 1 Mio".to_owned()
            }
            Ok(Err(error)) => error.to_string(),
        };
        // `kept` tombe ici : le processus est tué, le prochain appel en
        // relance un.
        Err(Lost::Gone(reason))
    }

    /// L'extension lancée et sa poignée de main passée.
    async fn open(&self, generation: u64) -> Result<Live, Lost> {
        let started = self
            .start
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .start();
        let Pipe { read, write, keep } =
            started.map_err(|error| Lost::Gone(format!("lancer : {error}")))?;
        let over = Arc::new(AtomicBool::new(false));
        let read = Bounded::new(read, self.bounds.reply, Arc::clone(&over));
        let opened = tokio::time::timeout(self.bounds.start, handshake(read, write)).await;
        let opened = opened.map_err(|_| Lost::Gone("aucune réponse au lancement".into()))?;
        let (running, _tools) = opened.map_err(Lost::Gone)?;
        Ok(Live {
            running,
            _keep: keep,
            over,
            generation,
        })
    }
}
