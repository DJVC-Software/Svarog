//! Ce que le serveur dit d'une analyse (SV-522), sur la ligne de son
//! média : `media_list`, et la ressource du projet que la fenêtre relit.
//!
//! ```json
//! "stabilization": [{"shakiness": 5, "state": "analyzing", "progress": 0.42}]
//! ```
//!
//! **Une ligne par force demandée** : deux clips d'un même média à deux
//! forces demandent deux analyses. L'état est l'un de `ready`,
//! `analyzing`, `waiting` (pas encore lancée), `cancelled`, `failed`
//! (avec `reason`) ou `unavailable` (ce ffmpeg n'a pas libvidstab).

use std::collections::{BTreeMap, BTreeSet};
use std::path::Path;

use serde_json::{Value, json};
use svarog_project::ProjectService;
use svarog_timeline::MediaId;

use super::Wanted;
use super::launch::{CANCELLED, UNAVAILABLE};
use crate::recipes::Status;
use crate::server::SvarogServer;

impl SvarogServer {
    /// Les analyses que les clips stabilisés du projet de `service`
    /// demandent, par média, chacune avec son état.
    pub(in crate::tools) fn analyses(
        &self,
        service: &ProjectService,
    ) -> BTreeMap<MediaId, Vec<Value>> {
        let (Ok(editor), Ok(dir)) = (service.editor(), service.stabilize_dir()) else {
            return BTreeMap::new();
        };
        let mut seen = BTreeSet::new();
        let mut said: BTreeMap<MediaId, Vec<Value>> = BTreeMap::new();
        for wanted in super::wanted(editor.timeline(), service.media().index()).into_values() {
            if seen.insert((wanted.media, wanted.shakiness)) {
                let line = analysis(self, &wanted, &dir);
                said.entry(wanted.media).or_default().push(line);
            }
        }
        said
    }
}

/// L'état de l'analyse `wanted`, rangée dans `dir`.
fn analysis(server: &SvarogServer, wanted: &Wanted, dir: &Path) -> Value {
    let shakiness = wanted.shakiness;
    if wanted.file(dir).is_file() {
        return json!({ "shakiness": shakiness, "state": "ready" });
    }
    match server.steady().jobs.status(wanted.media) {
        Some(Status::Generating { key, progress, .. }) if key == wanted.key => {
            json!({ "shakiness": shakiness, "state": "analyzing", "progress": progress })
        }
        Some(Status::Failed { key, reason }) if key == wanted.key => {
            let state = match reason.as_str() {
                UNAVAILABLE => "unavailable",
                CANCELLED => "cancelled",
                _ => "failed",
            };
            json!({ "shakiness": shakiness, "state": state, "reason": reason })
        }
        _ => json!({ "shakiness": shakiness, "state": "waiting" }),
    }
}
