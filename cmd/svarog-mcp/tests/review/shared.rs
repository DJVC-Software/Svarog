//! Le serveur que l'agent partage (ADR 0016), lancé par l'épreuve :
//! `svarog-mcp --http 127.0.0.1:0` sur la racine d'un [`Site`], comme les
//! épreuves du transport le lancent (`http/served.rs`), et qui journalise
//! chaque requête reçue (`RUST_LOG=debug`). L'agent y est une session brute
//! (`http/session.rs`), la fenêtre une session de plus, jointe par
//! `attach_http` (`shown.rs`).
//!
//! Le journal est celui du processus : ce qu'il compte, toutes les sessions
//! l'ont demandé, l'agent compris. rmcp y écrit une ligne
//! `received request` par requête reçue, le nom de l'outil appelé compris
//! (`service.rs:1540` de rmcp 3.3.0), et une ligne `serve finished` à la
//! fin de chaque session (`service.rs:1768`). Les sessions brutes de
//! l'agent ne finissent pas pendant une épreuve : seul `rmcp` les ferme,
//! au bout de 300 s sans requête.

use std::net::SocketAddr;
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};

use egui::vec2;
use egui_kittest::Harness;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use svarog_review::{HttpServer, ProjectPath, ServerUrl};

use super::served::Served;
use super::session::Session;
use super::shown::Shown;
use super::{Bounded, Outcome, PATIENCE, Site, oracle};

/// Ce que le journal compte d'un geste ou d'une lecture, dans cet ordre.
pub const TOOLS: [&str; 4] = [
    "project_open",
    "timeline_edit",
    "project_save",
    "project_close",
];

/// Ce que le journal écrit d'une lecture de ressource : le nom de la
/// requête de rmcp. L'adresse lue ne la distingue pas d'un abonnement, qui
/// la nomme aussi.
pub const RESOURCE_READ: &str = "ReadResourceRequest";

/// Ce que le journal écrit d'un abonnement à une ressource, de même : la
/// casse le distingue d'un désabonnement, `UnsubscribeRequest`.
pub const SUBSCRIBE: &str = "SubscribeRequest";

/// Le serveur partagé, sur la racine d'un site.
pub struct Shared {
    served: Served,
}

impl Shared {
    /// Le serveur sur la racine de `site`, chaque requête journalisée,
    /// `env` posé en plus.
    pub fn start(site: &Site, env: &[(&str, &str)]) -> Outcome<Self> {
        let logged = [&[("RUST_LOG", "debug")], env].concat();
        Ok(Self {
            served: Served::start(&site.root, &logged)?,
        })
    }

    /// L'adresse liée.
    pub const fn address(&self) -> SocketAddr {
        self.served.address()
    }

    /// Une session neuve de l'agent, sans jeton.
    pub fn agent(&self) -> Outcome<Session> {
        self.served.session()
    }

    /// La fenêtre jointe sur `runtime`, `token` présenté à la porte s'il est
    /// donné, et `project` ouvert par sa lecture si le processus n'en tient
    /// aucun.
    pub fn window(
        &self,
        runtime: &Bounded,
        token: Option<&str>,
        project: Option<PathBuf>,
    ) -> Outcome<Shown> {
        let server = HttpServer {
            url: ServerUrl::parse(&self.served.url("/mcp"))?,
            token: token.map(SecretString::new),
            project: project.map(ProjectPath::new).transpose()?,
            patience: PATIENCE,
        };
        Shown::joined(server, runtime)
    }

    /// La fenêtre jointe sur `runtime`, sans jeton, `project` ouvert par sa
    /// lecture si le processus n'en tient aucun, sur un écran assez large
    /// pour les médias et l'inspecteur (SV-349).
    pub fn wide_window(&self, runtime: &Bounded, project: PathBuf) -> Outcome<Shown> {
        let server = HttpServer {
            url: ServerUrl::parse(&self.served.url("/mcp"))?,
            token: None,
            project: Some(ProjectPath::new(project)?),
            patience: PATIENCE,
        };
        let wide = Harness::builder().with_size(vec2(1_600.0, 900.0));
        Shown::joined_in(server, runtime, wide)
    }

    /// La fenêtre jointe sur `runtime` au chemin `path` de ce serveur, tel
    /// quel, sans jeton ni projet.
    pub fn window_at(&self, runtime: &Bounded, path: &str) -> Outcome<Shown> {
        let server = HttpServer {
            url: ServerUrl::parse(&self.served.url(path))?,
            token: None,
            project: None,
            patience: PATIENCE,
        };
        Shown::joined(server, runtime)
    }

    /// Les requêtes de chacun des `tools` que le serveur a reçues, de
    /// toutes les sessions.
    pub fn received(&self, tools: &[&str]) -> Vec<usize> {
        let log = self.served.log();
        let count = |tool: &&str| {
            let named = |line: &&String| line.contains("received request") && line.contains(tool);
            log.iter().filter(named).count()
        };
        tools.iter().map(count).collect()
    }

    /// Les sessions que le serveur a finies.
    pub fn ended(&self) -> usize {
        let log = self.served.log();
        log.iter()
            .filter(|line| line.contains("serve finished"))
            .count()
    }

    /// Attend que le serveur ait fini plus de `before` sessions.
    pub fn until_ended(&self, before: usize) -> Outcome<()> {
        let deadline = Instant::now() + PATIENCE;
        while self.ended() <= before {
            if Instant::now() > deadline {
                return Err(format!("aucune session finie après les {before} premières").into());
            }
            thread::sleep(Duration::from_millis(10));
        }
        Ok(())
    }
}

/// L'agent ouvre le projet de `site` dans le processus.
pub fn open(agent: &mut Session, site: &Site) -> Outcome<()> {
    let path = oracle::path(site)?;
    agent.done("project_open", &json!({ "path": path }))?;
    Ok(())
}

/// Chaque page de `timeline_inspect`, puis chaque page de `media_list`,
/// que `session` lit du projet que le processus tient, sans l'ouvrir.
pub fn pages(session: &mut Session) -> Outcome<(Vec<Value>, Vec<Value>)> {
    let timeline = every_page(session, "timeline_inspect")?;
    let media = every_page(session, "media_list")?;
    Ok((timeline, media))
}

/// Chaque page de `tool`, la suivante nommée par le curseur de la
/// précédente.
fn every_page(session: &mut Session, tool: &str) -> Outcome<Vec<Value>> {
    let mut pages = Vec::new();
    let mut arguments = json!({ "limit": 100 });
    loop {
        let page = session.done(tool, &arguments)?;
        let next = page["next_cursor"].clone();
        pages.push(page);
        if next.is_null() {
            return Ok(pages);
        }
        arguments["cursor"] = next;
    }
}
