//! Le serveur MCP : identité, capacités, instructions, l'état qu'il tient
//! et le routeur qui porte les outils.
//!
//! L'état du serveur est le projet ouvert, et il n'y en a qu'un :
//! [`ProjectService`] (SV-119) derrière un [`Mutex`], que chaque outil
//! verrouille le temps de son appel. Le service refuse lui-même d'en ouvrir
//! un second et d'agir sans projet ouvert ; l'adaptateur n'a rien à redire
//! de l'état, il le lui demande.
//!
//! Les ressources arrivent par les méthodes de `ServerHandler`
//! (`server/handler.rs`) : celle du projet ouvert (SV-156, `resources.rs`),
//! lue sous le même verrou que les outils ; les prompts (SV-158) viendront
//! de même. Le transport est le choix du binaire, pas du serveur.
//!
//! Une session peut s'abonner à cette ressource (SV-276, `notify.rs`) : le
//! serveur d'une session tient sa place dans le registre des abonnés, que
//! [`SvarogServer::session`] tire neuve et que `clone` partage. La garde du
//! projet (`server/held.rs`) réveille les abonnés des autres places quand
//! un appel a changé ce que le service sert.
//!
//! Le serveur porte aussi les racines autorisées ([`Roots`], SV-164), que le
//! binaire déclare au démarrage : les outils qui prennent un chemin les
//! consultent avant d'appeler un service.
//!
//! Et le moteur de synthèse ([`SpeechEngine`], SV-148), derrière un `Arc` :
//! le serveur se clone, et chaque clone doit lire la même cellule, sans
//! quoi un moteur se construirait une fois par clone. Les tours de
//! l'aperçu (SV-149) de même : une image à la fois pour toutes les
//! sessions, non pour chacune.
//!
//! Un outil qui panique ne laisse pas son appel sans réponse : la panique
//! est rattrapée à la frontière de `call_tool`, journalisée une fois et
//! rendue en `-32603` (SV-219, `server/unwind.rs`). La lecture d'une
//! ressource passe par la même garde.

use std::fmt;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use rmcp::handler::server::tool::ToolRouter;
use svarog_project::ProjectService;
use tokio::sync::Semaphore;

use crate::generate::Generator;
use crate::notify::Slot;
use crate::render::RenderEngine;
use crate::roots::Roots;
use crate::schema::SchemaError;
use crate::sfx::SfxLibrary;
use crate::speech::SpeechEngine;
use crate::tools::{self, Reels};

pub use self::deadline::Deadlines;

/// Nom annoncé dans `serverInfo.name` : celui que les clients affichent et
/// que la configuration Claude Code (SV-161) nomme.
const SERVER_NAME: &str = "svarog";

// Ce que `initialize` dit du catalogue : version et op par outil (SV-491).
mod catalog;
// Un appel d'outil, de sa ligne de journal d'arrivée à celle de sa
// réponse, hors de l'exécuteur et sous son délai (SV-493).
mod call;
// Les délais limites des appels (SV-493).
mod deadline;
// Ce que le serveur répond au protocole, et ce qu'il annonce.
mod handler;
// La prise du projet, qui réveille les abonnés des autres sessions quand
// un appel a écrit (SV-276).
mod held;
#[cfg(test)]
mod tests;
// La frontière de chaque outil : une panique y devient une réponse
// `-32603` et une ligne de journal (SV-219).
mod unwind;

/// Le serveur MCP de Svarog.
///
/// Le service des médias n'est pas porté à part : c'est [`ProjectService`]
/// qui le tient, avec l'index du projet ouvert, et les outils `media_*`
/// (SV-142) passent par lui. Le rendu (SV-152) arrive par son port, dont
/// la file naît au premier `render_start` ; la parole (SV-148) de même,
/// par sa fabrique, que le premier outil de parole fera tourner.
#[derive(Clone)]
pub struct SvarogServer {
    /// Le cycle de vie du projet, partagé par les outils qui l'appellent.
    /// Un `Mutex` de `std` et non de `tokio` : ce que chaque outil en fait
    /// est court et ne rend pas la main. Un outil asynchrone — il y en a
    /// depuis SV-152 — laisse donc mourir la garde avant son premier
    /// `await`, et ce n'est pas une discipline : une garde de `std` n'est
    /// pas `Send`, et un futur qui la tiendrait au travers d'un `await` ne
    /// compilerait pas. Ce qui ne serait pas court ne se fait pas sous lui :
    /// la lecture d'un `project_open` se fait hors de ce `Mutex`, et chaque
    /// appel se joue hors de l'exécuteur, si bien qu'un appel qui l'attend
    /// n'immobilise jamais un fil de l'exécuteur (SV-493, `server/call.rs`).
    project: Arc<Mutex<ProjectService>>,
    /// Le moteur de rendu, qui construit sa file au premier besoin.
    renders: Arc<dyn RenderEngine>,
    /// Les tours de l'aperçu : une image se rend à la fois, quelle que
    /// soit la session qui la demande (SV-149, `tools/preview.rs`).
    previews: Arc<Semaphore>,
    /// Les rendus de lecture en cours, que toutes les sessions partagent
    /// (SV-366, `tools/preview/play.rs`).
    reels: Arc<Reels>,
    /// Le moteur de synthèse, construit au premier outil de parole.
    speech: Arc<SpeechEngine>,
    /// Les racines sous lesquelles un chemin de l'agent est accepté.
    roots: Arc<Roots>,
    /// La bibliothèque de bruitages de `add_sfx`, si le binaire en a câblé
    /// une (SV-476).
    sfx: Option<Arc<SfxLibrary>>,
    /// Le fichier où Diffusion écrit de quoi prévoir un brouillon
    /// (SV-463), si le binaire en a câblé un.
    forecasts: Option<Arc<PathBuf>>,
    /// Ce qui génère les sons de `media_import {generate}`, si le binaire
    /// l'a câblé (SV-472).
    generator: Option<Arc<dyn Generator>>,
    /// Ce que chaque appel d'outil est attendu au plus (SV-493).
    deadlines: Deadlines,
    tool_router: ToolRouter<Self>,
    /// La place de la session dans le registre des abonnés (SV-276).
    slot: Arc<Slot>,
}

// `ProjectService` porte des adaptateurs derrière `dyn` : rien à dériver, et
// rien d'utile à montrer d'un service dont l'état est un fichier ouvert.
impl fmt::Debug for SvarogServer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SvarogServer")
            .field("tools", &self.tool_router.list_all().len())
            .finish_non_exhaustive()
    }
}

impl SvarogServer {
    /// Le serveur sur `project`, `renders`, `speech` et `roots`, tous ses
    /// outils publiés.
    ///
    /// Rien n'est lancé ni sondé ici : `renders` ne construit sa file
    /// qu'au premier rendu demandé, `speech` son moteur qu'au premier outil
    /// de parole, et `roots` a été résolu par l'appelant.
    ///
    /// # Errors
    ///
    /// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère
    /// pas : le serveur ne démarre pas plutôt que de publier un catalogue
    /// amputé, que l'agent lirait comme complet.
    pub fn new(
        project: ProjectService,
        renders: Arc<dyn RenderEngine>,
        speech: SpeechEngine,
        roots: Arc<Roots>,
    ) -> Result<Self, SchemaError> {
        Ok(Self {
            project: Arc::new(Mutex::new(project)),
            renders,
            previews: tools::preview_turns(),
            reels: Arc::default(),
            speech: Arc::new(speech),
            roots,
            sfx: None,
            forecasts: None,
            generator: None,
            deadlines: Deadlines::default(),
            tool_router: tools::router()?,
            slot: Slot::first(),
        })
    }

    /// Le même serveur, avec la bibliothèque de bruitages que `add_sfx` lit
    /// (SV-476). Sans elle, `add_sfx` est refusé en `sfx_unavailable`.
    #[must_use]
    pub fn with_sfx(mut self, library: SfxLibrary) -> Self {
        self.sfx = Some(Arc::new(library));
        self
    }

    /// Le même serveur, avec le fichier de prévision que Diffusion écrit
    /// (SV-463) : `timeline_inspect` avec `checks` et `network` y lit de
    /// quoi prévoir le brouillon. Sans lui, la prévision se tait.
    #[must_use]
    pub fn with_forecasts(mut self, path: PathBuf) -> Self {
        self.forecasts = Some(Arc::new(path));
        self
    }

    /// Le même serveur, avec ce qui génère les sons de
    /// `media_import {generate}` (SV-472). Sans lui, une génération est
    /// refusée en `no_generator`.
    #[must_use]
    pub fn with_generator(mut self, generator: Arc<dyn Generator>) -> Self {
        self.generator = Some(generator);
        self
    }

    /// Le même serveur, sous d'autres délais limites que ceux de
    /// [`Deadlines::default`].
    #[must_use]
    pub fn with_deadlines(mut self, deadlines: Deadlines) -> Self {
        self.deadlines = deadlines;
        self
    }

    /// Le serveur d'une session neuve : le même projet, et tout ce que ce
    /// serveur partage, sous une place à elle dans le registre des abonnés.
    ///
    /// C'est ce que le transport doit servir à chaque session. Un `clone`
    /// garde la place de celui dont il vient : deux sessions servies par
    /// deux clones seraient une seule pour le registre, et l'écriture de
    /// l'une, tenue pour celle de l'émettrice, ne serait pas dite à
    /// l'autre.
    #[must_use]
    pub fn session(&self) -> Self {
        Self {
            slot: self.slot.sibling(),
            ..self.clone()
        }
    }

    /// Le moteur de rendu, tel que le binaire l'a câblé.
    pub(crate) fn renders(&self) -> &dyn RenderEngine {
        self.renders.as_ref()
    }

    /// Les tours de l'aperçu, partagés : un tour se tient hors de
    /// l'exécuteur, sur le fil qui rend l'image, sans tenir le serveur.
    pub(crate) fn previews(&self) -> Arc<Semaphore> {
        Arc::clone(&self.previews)
    }

    /// Les rendus de lecture en cours.
    pub(crate) fn reels(&self) -> &Reels {
        self.reels.as_ref()
    }

    /// Ce qui génère les sons, si le binaire l'a câblé.
    pub(crate) fn generator(&self) -> Option<Arc<dyn Generator>> {
        self.generator.clone()
    }

    /// La bibliothèque de bruitages, si le binaire en a câblé une.
    pub(crate) fn sfx(&self) -> Option<&SfxLibrary> {
        self.sfx.as_deref()
    }

    /// Le fichier de prévision, si le binaire en a câblé un.
    pub(crate) fn forecasts(&self) -> Option<&Path> {
        self.forecasts.as_deref().map(PathBuf::as_path)
    }

    /// Le moteur de synthèse, tel que le binaire l'a câblé.
    ///
    /// Rendu partagé et non emprunté : une synthèse se joue sur un fil hors
    /// de l'exécuteur (`spawn_blocking`), qui doit tenir le moteur sans
    /// tenir le serveur.
    pub(crate) fn speech(&self) -> Arc<SpeechEngine> {
        Arc::clone(&self.speech)
    }

    /// Les délais limites des appels.
    pub(crate) fn deadlines(&self) -> Deadlines {
        self.deadlines
    }

    /// Les racines autorisées, telles que le binaire les a déclarées.
    pub(crate) fn roots(&self) -> &Roots {
        self.roots.as_ref()
    }

    /// Combien de sessions le registre des abonnés tient.
    #[cfg(test)]
    pub(crate) fn subscribed(&self) -> usize {
        self.slot.subscribed()
    }

    /// Le registre des abonnés, tenu jusqu'à la chute de ce qui est rendu.
    #[cfg(test)]
    pub(crate) fn registry(&self) -> impl Sized + '_ {
        self.slot.registry()
    }
}
