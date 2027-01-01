//! Adaptateur entrant : outils MCP (rmcp) -> cas d'usage
//!
//! Voir `docs/INGENIERIE.md` § 2.6 et l'ADR 0007. Le serveur
//! ([`SvarogServer`]) porte l'identité, les capacités et l'état — le projet
//! ouvert, un seul par serveur ; le binaire `cmd/svarog-mcp` câble les
//! services, choisit le transport et le lance. Un outil valide ses entrées
//! à la frontière et appelle un service : il ne contient pas de logique
//! métier. Quand il refuse, il rend une [`ToolError`] —
//! `{ code, message, details }` dans un résultat `is_error: true` —, jamais
//! une erreur de protocole : l'agent réagit à un code, pas à une phrase.
//! Les paramètres d'un outil se déclarent par une structure dont `schemars`
//! tire le schéma ([`schema`]) : ce que le schéma refuse n'atteint jamais
//! l'outil et revient sous la même forme de refus. Le rendu (SV-152)
//! arrive par un port, [`RenderEngine`] : sa file naît au premier
//! `render_start`, jamais au démarrage, parce que la construire sonde le
//! poste. Les chemins que l'agent donne sont bornés par les racines que le
//! binaire déclare ([`Roots`], SV-164) : ce qui ne tombe pas sous l'une
//! d'elles est refusé avant tout accès **au chemin visé**. La résolution,
//! elle, canonicalise le chemin reçu et ses ancêtres, et c'est bien un
//! accès disque ; ce qu'aucun chemin refusé n'obtient, c'est une ouverture.
//! La même borne juge les chemins de médias qu'un fichier de projet relu
//! nomme, par le port `PathGuard` de `svarog_project`. La synthèse vocale
//! (SV-148) arrive par une fabrique, [`SpeechEngine`] : le moteur naît au
//! premier outil de parole, et un moteur indisponible, une clé absente ou
//! le mode hors ligne y deviennent un refus nommé
//! ([`SynthesizerUnavailable`]), jamais un serveur qui ne démarre pas.
//! L'état du projet ouvert se lit aussi en ressource (SV-156,
//! `resources.rs`), d'un tenant sous le verrou du projet, et s'écoute :
//! une session abonnée apprend ce que les autres y ont changé (SV-276,
//! `notify.rs`). Ce qui fait voir une trame (SV-149, [`Preview`]) naît
//! avec la file de rendu, par le même port : l'outil `preview` copie ce
//! qu'il regarde sous le verrou du projet, et rend hors de lui.

pub mod error;
pub mod generate;
mod notify;
pub mod recipes;
pub mod render;
mod resources;
pub mod roots;
pub mod schema;
pub mod server;
mod sfx;
pub mod speech;
pub mod steady;
#[cfg(test)]
mod testing;
mod tools;

pub use error::{ToolError, ToolFailure, tool_error};
pub use generate::{GenerateError, Generated, Generating, Generator, SoundKind, SoundRequest};
pub use recipes::{Generators, Job, Offer, Progress, Running};
pub use render::{EngineError, Preview, RenderEngine, Unavailable};
pub use roots::{Roots, RootsError};
pub use schema::SchemaError;
pub use server::{Deadlines, SvarogServer};
pub use sfx::SfxLibrary;
pub use speech::{SpeechEngine, SynthesizerUnavailable};
pub use steady::Steadier;
