//! Ce que le serveur dit d'un bloc imbriqué (SV-525), sur la ligne de son
//! média : `media_list`, et la ressource du projet que la fenêtre relit.
//!
//! ```json
//! "nested": {"name": "Bloc 1", "state": "rendering", "progress": 0.42}
//! ```
//!
//! L'état est l'un de `ready`, `rendering`, `waiting` (un média qu'il
//! cite n'a pas encore de fichier, ou le rendu n'est pas lancé) ou
//! `failed` (avec `reason`). La ligne d'un bloc porte son nom en
//! `file_name` : son fichier n'est qu'une clé du cache.

use serde_json::{Value, json};
use svarog_media::Nested;
use svarog_project::ProjectService;
use svarog_timeline::{MediaId, Timecode};

use crate::recipes::Status;
use crate::server::SvarogServer;

/// Un bloc tel que `media_list` le montre.
pub(in crate::tools) struct Said {
    /// Le bloc.
    pub(in crate::tools) media: MediaId,
    /// Sa durée, pour la ligne d'un bloc sans fichier encore.
    pub(in crate::tools) duration: Timecode,
    /// Son nom, en `file_name`.
    pub(in crate::tools) name: String,
    /// `nested` : son nom et son état.
    pub(in crate::tools) line: Value,
}

impl SvarogServer {
    /// Les blocs du projet de `service`, chacun avec son état.
    pub(in crate::tools) fn nests_said(&self, service: &ProjectService) -> Vec<Said> {
        let index = service.media().index();
        let settings = service
            .editor()
            .ok()
            .map(|editor| editor.timeline().settings());
        index
            .nested_media()
            .map(|(media, nested)| {
                let key = settings.and_then(|settings| index.nest_key(media, settings));
                let ready = index.entry(media).is_some() && nested.served == key;
                Said {
                    media,
                    duration: nested.nest.duration(),
                    name: nested.name.clone(),
                    line: self.state(media, nested, (key, ready)),
                }
            })
            .collect()
    }

    /// `nested` du bloc `media`, selon sa clé et son fichier.
    fn state(
        &self,
        media: MediaId,
        nested: &Nested,
        (key, ready): (Option<String>, bool),
    ) -> Value {
        let name = nested.name.as_str();
        if ready {
            return json!({ "name": name, "state": "ready" });
        }
        match (self.nests().status(media), key) {
            (Some(Status::Generating { key, progress, .. }), Some(wanted)) if key == wanted => {
                json!({ "name": name, "state": "rendering", "progress": progress })
            }
            (Some(Status::Failed { key, reason }), Some(wanted)) if key == wanted => {
                json!({ "name": name, "state": "failed", "reason": reason })
            }
            _ => json!({ "name": name, "state": "waiting" }),
        }
    }
}
