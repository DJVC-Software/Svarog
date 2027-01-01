//! Les requêtes de l'image d'un clip : ses effets (SV-446), son
//! incrustation et son masque (SV-447), chacun écrit entier, ou `null`
//! pour le retirer. Hors de `setting.rs`, qui passerait 300 lignes.

use rmcp::model::JsonObject;
use serde_json::json;
use svarog_timeline::{Key, Mask, Stabilization, VideoEffects};

use super::{fields, text};
use crate::domain::{ItemId, Op};

/// Les effets, l'incrustation ou le masque que `op` écrit ; rien pour une
/// autre opération, que `request.rs` ne mène pas ici.
pub(super) fn looked(op: &Op) -> JsonObject {
    match op {
        Op::Picture { clip, effects } => picture(clip, effects),
        Op::Key { clip, key } => self::key(clip, *key),
        Op::Mask { clip, mask } => self::mask(clip, mask.as_deref()),
        // La liste entière, dans son ordre (SV-510) : `[]` les retire tous.
        Op::Added(clip, effects) => fields([
            ("op", text("set_clip")),
            ("clip_id", text(&clip.0)),
            ("extension_effects", json!(effects)),
        ]),
        _ => JsonObject::new(),
    }
}

/// La stabilisation `steady` du clip `clip` (SV-522), écrite entière, ou
/// l'arrêt de l'analyse seul.
pub(super) fn steadied(clip: &ItemId, steady: Option<Stabilization>) -> JsonObject {
    let written = steady.map_or(json!({ "cancel": true }), |steady| json!(steady));
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("stabilization", written),
    ])
}

/// Les effets `effects` de l'image du clip `clip` (SV-446), écrits
/// entiers : chaque force nommée, nulle comprise — le fichier la tait, le
/// serveur garderait l'ancienne —, et la LUT, ou `null` pour aucune. Rien
/// du son : `effects` refuse les deux familles dans un appel.
fn picture(clip: &ItemId, effects: &VideoEffects) -> JsonObject {
    let [blur, sharpen, vignette, grain, monochrome] = effects.amounts();
    let written = serde_json::json!({
        "blur": blur, "sharpen": sharpen, "vignette": vignette,
        "grain": grain, "monochrome": monochrome, "lut": effects.lut,
    });
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("effects", written),
    ])
}

/// L'incrustation `key` du clip `clip`, chaque réglage nommé, ou `null`.
fn key(clip: &ItemId, key: Option<Key>) -> JsonObject {
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("key", json!(key)),
    ])
}

/// Le masque `mask` du clip `clip`, chaque mesure nommée — le fichier tait
/// celles qui valent leur défaut, le serveur garderait les anciennes —,
/// ou `null`.
fn mask(clip: &ItemId, mask: Option<&Mask>) -> JsonObject {
    let written = mask.map_or(serde_json::Value::Null, |mask| {
        json!({
            "shape": mask.shape,
            "x": mask.x, "y": mask.y, "width": mask.width, "height": mask.height,
            "feather": mask.feather, "invert": mask.invert,
        })
    });
    fields([
        ("op", text("set_clip")),
        ("clip_id", text(&clip.0)),
        ("mask", written),
    ])
}
