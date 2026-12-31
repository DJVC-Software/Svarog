//! L'objet `svarog` que chaque appel d'outil d'extension reçoit (ADR
//! 0019) : de quoi monter par le serveur de Svarog, comme un agent.
//!
//! **Le jeton passe ici, jamais en argument de commande**, que tout
//! processus du poste lit. Il n'est écrit que dans la requête `tools/call`,
//! sur le tube de l'extension.
//!
//! **La clé `svarog` est réservée** : si le formulaire d'un outil portait
//! un champ de ce nom, celui de la fenêtre le remplace, pour qu'une
//! extension ne lise jamais un serveur que l'utilisateur aurait tapé.

use serde_json::{Map, Value, json};
use svarog_platform::secret::SecretString;

/// La clé réservée des arguments.
pub const KEY: &str = "svarog";

/// Le serveur où une extension monte, et le projet qu'il tient.
#[derive(Clone, Debug)]
pub struct Session {
    /// Le point MCP du serveur HTTP.
    pub server: String,
    /// Le jeton que sa porte exige, s'il en exige un.
    pub token: Option<SecretString>,
    /// Le chemin absolu du projet.
    pub project: String,
}

/// Un appel qu'on demande à une extension.
#[derive(Clone, Debug, PartialEq)]
pub struct Request {
    /// L'outil appelé.
    pub tool: String,
    /// Ses arguments, tels que son formulaire les donne.
    pub arguments: Map<String, Value>,
}

/// Où en est la fenêtre au moment de l'appel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Here {
    /// La tête de lecture, en `"num/den"` de secondes.
    pub playhead: String,
    /// Les clips choisis, par identifiant.
    pub selection: Vec<String>,
}

impl Session {
    /// `arguments`, avec l'objet `svarog` de cette session et de `here`.
    #[must_use]
    pub fn sealed(&self, mut arguments: Map<String, Value>, here: &Here) -> Map<String, Value> {
        let token = self.token.as_ref().map(SecretString::expose_secret);
        let object = json!({
            "server": self.server,
            "token": token,
            "project": self.project,
            "playhead": here.playhead,
            "selection": here.selection,
        });
        arguments.insert(KEY.to_owned(), object);
        arguments
    }
}
