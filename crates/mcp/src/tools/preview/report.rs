//! Ce que `preview` rend : un objet qui dit ce que l'image montre, et
//! l'image en bloc à côté, jamais en base64 dans l'objet (ADR 0007).
//!
//! `media_id` recopie le média regardé, `null` pour la timeline ; `block`,
//! le bloc dont le contenu est regardé (SV-551), absent sinon. `at` est
//! l'instant que la trame porte : celui de la trame qui contient l'instant
//! demandé, sur la grille de la timeline ou sur celle du média — le calage
//! se dit, il ne se tait pas (`compile/single.rs`, `medium.rs`). `read` dit
//! si la trame a été lue d'un proxy ou des sources (SV-287) : un aperçu
//! proxy n'est pas la même image, et un client ne lit pas le journal du
//! moteur pour le savoir. `quality` est la qualité WebP qui a tenu sous le
//! plafond, `null` en PNG.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmcp::model::{CallToolResult, ContentBlock};
use serde_json::{Map, Value, json};

use crate::error::text;
use crate::tools::media::mime;
use crate::tools::time;

use super::params::Source;
use super::sight::Seen;

/// La réponse de l'op `frame` : l'objet, puis le bloc image.
pub(super) fn answer(source: Source, seen: &Seen) -> CallToolResult {
    let mut fields = Map::new();
    let looked_at = match source {
        Source::Timeline | Source::Block(_) => Value::Null,
        Source::Media(id) => text(id),
    };
    fields.insert("media_id".to_owned(), looked_at);
    if let Source::Block(id) = source {
        fields.insert("block".to_owned(), text(id));
    }
    time::write(&mut fields, "at", seen.frame.pts);
    fields.insert("width".to_owned(), json!(seen.frame.width));
    fields.insert("height".to_owned(), json!(seen.frame.height));
    let format = seen.picture.format;
    fields.insert("format".to_owned(), json!(format.extension()));
    fields.insert("quality".to_owned(), json!(seen.picture.quality));
    fields.insert("read".to_owned(), json!(seen.read.to_string()));
    let mut result = CallToolResult::structured(Value::Object(fields));
    let image = ContentBlock::image(STANDARD.encode(&seen.picture.bytes), mime(format));
    result.content.push(image);
    result
}
