//! Les conseils avant de publier (SV-439) dans la réponse du contrôle :
//! ce que l'appel ajoute pour un réseau visé, et ce qu'il en relit. Un
//! conseil d'un code ou d'un verdict que la fenêtre ne connaît pas est
//! passé — un serveur plus récent.

use rmcp::model::JsonObject;
use serde::Deserialize;
use serde_json::Value;
use svarog_timeline::Timecode;

use crate::domain::{Aim, ItemId, Origin, Tip, Verdict};

/// Un conseil, tel que le serveur l'écrit.
#[derive(Deserialize)]
pub(super) struct Raw {
    code: String,
    verdict: String,
    note: String,
    at: String,
    #[serde(default)]
    clip_ids: Vec<ItemId>,
    #[serde(default)]
    layer_ids: Vec<ItemId>,
}

/// `network`, `keyword`, `caption` et `slot` d'`aim` ajoutés aux
/// arguments ; un texte vide n'est pas envoyé.
pub(super) fn aimed(arguments: &mut JsonObject, aim: &Aim) {
    arguments.insert("network".to_owned(), Value::from(aim.network.as_str()));
    for (name, text) in [("keyword", &aim.keyword), ("caption", &aim.caption)] {
        if !text.trim().is_empty() {
            arguments.insert(name.to_owned(), Value::from(text.trim()));
        }
    }
    if let Some(slot) = aim.slot.and_then(super::forecast::written) {
        arguments.insert("slot".to_owned(), slot);
    }
}

/// Le conseil `raw` ; `None` pour un code inconnu ou un instant
/// illisible, que `read` juge.
pub(super) fn tip(raw: Raw, read: impl Fn(&str) -> Option<Timecode>) -> Option<Tip> {
    let verdict = Verdict::read(&raw.verdict)?;
    let at = read(&raw.at)?;
    let mut items = raw.clip_ids;
    items.extend(raw.layer_ids);
    Some(Tip {
        code: raw.code,
        verdict,
        origin: Origin::Consensus,
        note: raw.note,
        at,
        items,
    })
}
