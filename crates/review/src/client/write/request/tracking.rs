//! `set_clip { transform: { follow } }` (SV-502) : le suivi du sujet d'un
//! clip, chaque réglage tel que l'inspecteur le montre. Le serveur garde
//! ce que l'appel ne nomme pas : le média du clip, sa première boîte, la
//! zone au centre du cadre, l'entrée et la sortie d'un punch-in.

use rmcp::model::JsonObject;
use serde_json::json;

use super::{fields, text, time};
use crate::domain::{ItemId, Tracking};

/// L'appel qui suit le sujet du clip `clip` comme `tracking` le demande.
pub(super) fn followed(clip: &ItemId, tracking: &Tracking) -> JsonObject {
    let mut follow = json!({
        "track_file": tracking.file,
        "zoom": tracking.zoom,
        "smoothing": time(tracking.smoothing),
    });
    if let Some(punch_in) = &tracking.punch_in {
        follow["punch_in"] = json!({
            "cue": punch_in.cue,
            "zoom": punch_in.zoom,
            "language": punch_in.language,
        });
    }
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("transform", json!({ "follow": follow })),
    ])
}
