//! Un serveur MCP quelconque, comme fournisseur : par son adresse HTTP, ou
//! par une commande lancée sans shell.
//!
//! **Le lancement est celui des extensions** (SV-407, ADR 0019) : le
//! [`Process`] de `extension/start.rs`, sa sortie d'erreur dans un journal,
//! sa sortie bornée à 1 Mio par message (`Bounded`), et la même poignée de
//! main suivie de `tools/list` (`handshake`). Une adresse HTTP passe par le
//! transport streamable de rmcp sur le client https de Buffer, le jeton
//! éventuel en `Authorization: Bearer`.
//!
//! **Une session par demande** : on ouvre, on lit les outils, on appelle,
//! on ferme. Un serveur que personne n'utilise ne tourne pas.

mod offer;

use std::any::Any;
use std::future::Future;
use std::path::PathBuf;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::AtomicBool;

use rmcp::model::{CallToolRequestParams, Tool};
use rmcp::service::{RoleClient, RunningService};
use rmcp::transport::StreamableHttpClientTransport;
use rmcp::transport::streamable_http_client::StreamableHttpClientTransportConfig;
use serde::{Deserialize, Serialize};
use svarog_platform::secret::SecretString;

use super::error::ProviderError;
use super::kind::{Ask, Capability, ImageAsk, Made, Media, SoundAsk, TextAsk};
use super::port::{Probe, Provider, Reply};
use crate::extension::{BOUNDS, Bounded, Pipe, Process, Quiet, Start, handshake};

/// Comment joindre un serveur MCP.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Reach {
    /// Son point MCP en HTTP streamable.
    Url(String),
    /// Son programme, puis ses arguments, lancés sans shell.
    Command(Vec<String>),
}

/// Un serveur ouvert, sa poignée de main passée, et ses outils.
pub(crate) struct Opened {
    running: RunningService<RoleClient, Quiet>,
    tools: Vec<Tool>,
    /// Lâché, le processus est tué.
    _keep: Box<dyn Any + Send>,
}

/// Ce qui ouvre une session : un processus, une adresse, ou un tube en
/// mémoire dans les épreuves.
pub(crate) trait Connect: Send + Sync + 'static {
    fn connect(&self) -> Pin<Box<dyn Future<Output = Result<Opened, String>> + Send + '_>>;
}

/// Une session sur les deux bouts que `start` lance.
pub(crate) struct Piped<S>(pub S);

impl<S: Start + Clone + Sync> Connect for Piped<S> {
    fn connect(&self) -> Pin<Box<dyn Future<Output = Result<Opened, String>> + Send + '_>> {
        Box::pin(async move {
            let Pipe { read, write, keep } = self
                .0
                .clone()
                .start()
                .map_err(|error| format!("lancer : {error}"))?;
            let read = Bounded::new(read, BOUNDS.reply, Arc::new(AtomicBool::new(false)));
            let opened = tokio::time::timeout(BOUNDS.start, handshake(read, write)).await;
            let (running, tools) =
                opened.map_err(|_| "aucune réponse au lancement".to_owned())??;
            Ok(Opened {
                running,
                tools,
                _keep: keep,
            })
        })
    }
}

/// Une session HTTP sur `url`, avec `token` s'il y en a un.
struct Http {
    url: String,
    token: Option<SecretString>,
}

impl Connect for Http {
    fn connect(&self) -> Pin<Box<dyn Future<Output = Result<Opened, String>> + Send + '_>> {
        Box::pin(async move {
            let client = crate::buffer::https::client(BOUNDS.call)?;
            let mut config = StreamableHttpClientTransportConfig::with_uri(self.url.as_str());
            if let Some(token) = &self.token {
                config = config.auth_header(token.expose_secret());
            }
            let transport = StreamableHttpClientTransport::with_client(client, config);
            let opening = async {
                let running = rmcp::serve_client(Quiet, transport)
                    .await
                    .map_err(|error| format!("poignée de main : {error}"))?;
                let tools = running
                    .peer()
                    .list_all_tools()
                    .await
                    .map_err(|error| format!("tools/list : {error}"))?;
                Ok::<_, String>((running, tools))
            };
            let opened = tokio::time::timeout(BOUNDS.start, opening).await;
            let (running, tools) = opened.map_err(|_| "aucune réponse".to_owned())??;
            Ok(Opened {
                running,
                tools,
                _keep: Box::new(()),
            })
        })
    }
}

/// Un serveur MCP, fournisseur.
pub(crate) struct McpServer {
    connect: Box<dyn Connect>,
}

impl McpServer {
    /// Le serveur que `reach` joint ; une commande se lance depuis `dir`,
    /// sa sortie d'erreur dans `journal`.
    pub(crate) fn new(
        reach: &Reach,
        token: Option<SecretString>,
        (dir, journal): (PathBuf, PathBuf),
    ) -> Self {
        let connect: Box<dyn Connect> = match reach {
            Reach::Url(url) => Box::new(Http {
                url: url.clone(),
                token,
            }),
            Reach::Command(command) => Box::new(Piped(Process {
                command: command.clone(),
                dir,
                journal,
            })),
        };
        Self { connect }
    }

    /// Le serveur que `connect` ouvre : un tube en mémoire.
    #[cfg(test)]
    pub(crate) fn with(connect: Box<dyn Connect>) -> Self {
        Self { connect }
    }

    /// Ouvre une session, appelle le premier outil retenu pour la sorte
    /// de `ask`, et lit sa réponse.
    async fn call(&self, ask: Ask) -> Result<Made, ProviderError> {
        let opened = self
            .connect
            .connect()
            .await
            .map_err(ProviderError::Unreachable)?;
        let capability = offer::capability(&ask);
        let offered = offer::offered(&opened.tools);
        let tool = offered
            .iter()
            .find(|offered| offered.capability == capability)
            .and_then(|offered| opened.tools.iter().find(|tool| tool.name == offered.name))
            .ok_or_else(|| {
                ProviderError::Incomplete(format!(
                    "aucun outil de {} sur ce serveur",
                    capability.name()
                ))
            })?;
        // Un exemple que l'outil ne prend pas ne se perd pas en silence :
        // le son rendu ne le suivrait pas.
        let example = matches!(&ask, Ask::Sound(sound) if sound.reference.is_some());
        if example && !offer::takes(&tool.input_schema).reference {
            let _ = opened.running.cancel().await;
            return Err(ProviderError::NoExample);
        }
        let arguments = offer::arguments(&tool.input_schema, &ask);
        let params = CallToolRequestParams::new(tool.name.to_string()).with_arguments(arguments);
        let called =
            tokio::time::timeout(BOUNDS.call, opened.running.peer().call_tool(params)).await;
        let result = called
            .map_err(|_| ProviderError::Unreachable("aucune réponse de l'outil".into()))?
            .map_err(|error| ProviderError::Unreachable(error.to_string()))?;
        // Fermée ou déjà tombée, la session ne sert plus.
        let _ = opened.running.cancel().await;
        offer::decoded(&result, capability)
    }
}

impl Provider for McpServer {
    fn probe(&self) -> Reply<'_, Probe> {
        Box::pin(async move {
            let opened = self
                .connect
                .connect()
                .await
                .map_err(ProviderError::Unreachable)?;
            let tools = offer::offered(&opened.tools);
            let said = format!(
                "{} outils, dont {} retenus",
                opened.tools.len(),
                tools.len()
            );
            let _ = opened.running.cancel().await;
            Ok(Probe { said, tools })
        })
    }

    fn text<'a>(&'a self, ask: &'a TextAsk) -> Reply<'a, String> {
        Box::pin(async move {
            match self.call(Ask::Text(ask.clone())).await? {
                Made::Text(text) => Ok(text),
                _ => Err(ProviderError::Unsupported),
            }
        })
    }

    fn sound<'a>(&'a self, ask: &'a SoundAsk) -> Reply<'a, Media> {
        Box::pin(async move {
            match self.call(Ask::Sound(ask.clone())).await? {
                Made::Sound(media) => Ok(media),
                _ => Err(ProviderError::Unsupported),
            }
        })
    }

    fn image<'a>(&'a self, ask: &'a ImageAsk) -> Reply<'a, Media> {
        Box::pin(async move {
            match self.call(Ask::Image(ask.clone())).await? {
                Made::Image(media) => Ok(media),
                _ => Err(ProviderError::Unsupported),
            }
        })
    }
}

/// Les sortes que `probe` a retenues, sans doublon, dans l'ordre des
/// cartes.
#[must_use]
pub(crate) fn capabilities(probe: &Probe) -> Vec<Capability> {
    Capability::ALL
        .into_iter()
        .filter(|capability| {
            probe
                .tools
                .iter()
                .any(|tool| tool.capability == *capability)
        })
        .collect()
}
