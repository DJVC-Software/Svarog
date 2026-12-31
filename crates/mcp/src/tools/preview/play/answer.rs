//! La réponse de l'op `play` (SV-454) : la liste ordonnée des morceaux de
//! l'image, chacun avec son fichier, son intervalle et s'il est prêt, et
//! le son d'un seul tenant. La fenêtre les lit elle-même, dès que le
//! morceau sous sa tête de lecture et le son sont prêts.
//!
//! Une lecture mixée en direct (SV-469, `live`) n'a pas de son entier :
//! la réponse donne ses `sources`, chacune avec son fichier une fois
//! décodée, et sa `stem`, le son rendu des clips qui ne se mixent pas,
//! chacun nommé avec sa raison ; `stem` est absente quand tout se mixe.
//!
//! Une lecture aux titres dessinés chez qui lit (SV-470, `live_text`)
//! donne `texts` : les calques qui restent dans l'image, chacun avec sa
//! raison.
//!
//! Une lecture dont qui lit ne sait pas dessiner certaines répliques
//! (SV-479, `subtitle_cues`) donne `subtitles` : la langue et les rangs
//! des répliques que les morceaux incrustent.
//!
//! `status` dit `ready` quand tout est fini, `rendering` sinon, avec la
//! part des fichiers déjà rendus : une fenêtre qui lit déjà n'a pas à
//! attendre `ready`, un agent qui veut tout le montage, si.

use rmcp::model::CallToolResult;
use serde_json::{Map, Value, json};

use crate::error::text;
use crate::tools::time;

use super::sources::Source;
use super::stem::Stem;
use super::take::Take;
use super::{Made, Step};

/// La réponse de `play` pour `take`, où en sont ses fichiers selon
/// `made`, et ses sources selon `sources` quand il se mixe en direct.
pub(super) fn answer(take: &Take, made: &Made, sources: Option<&[Source]>) -> CallToolResult {
    let mut fields = Map::new();
    progress(&mut fields, made, sources);
    time::write(&mut fields, "duration", take.duration);
    fields.insert("width".to_owned(), json!(take.resolution.0));
    fields.insert("height".to_owned(), json!(take.resolution.1));
    if let Some(sound) = made.sound {
        let sound = json!({
            "file": take.sound.file.to_string_lossy(),
            "ready": sound == Step::Ready,
        });
        fields.insert("sound".to_owned(), sound);
    }
    if let Some(sources) = sources {
        fields.insert("sources".to_owned(), sources_of(sources));
    }
    if let (Some(stem), Some(step)) = (&take.stem, made.stem) {
        fields.insert("stem".to_owned(), stem_of(stem, step));
    }
    if let Some(kept) = &take.letters {
        let texts = kept
            .iter()
            .map(|layer| json!({ "layer_id": text(*layer), "reason": "typewriter" }));
        fields.insert("texts".to_owned(), Value::Array(texts.collect()));
    }
    if let Some(captions) = &take.captions {
        let subtitles = json!({ "language": captions.language, "cues": captions.cues });
        fields.insert("subtitles".to_owned(), subtitles);
    }
    fields.insert("pieces".to_owned(), pieces_of(take, made));
    CallToolResult::structured(Value::Object(fields))
}

/// `status`, et `percent` tant que tout n'est pas prêt : les morceaux, le
/// son ou la tige, et les sources à décoder comptent chacun pour un.
fn progress(fields: &mut Map<String, Value>, made: &Made, sources: Option<&[Source]>) {
    let decoded = sources.unwrap_or_default().iter();
    let decoded = decoded.map(|(_, file)| {
        if file.is_some() {
            Step::Ready
        } else {
            Step::Rendering
        }
    });
    let steps: Vec<Step> = made
        .pieces
        .iter()
        .chain(&made.sound)
        .chain(&made.stem)
        .copied()
        .chain(decoded)
        .collect();
    let total = steps.len();
    let ready = steps.iter().filter(|step| **step == Step::Ready).count();
    if ready == total {
        fields.insert("status".to_owned(), json!("ready"));
    } else {
        fields.insert("status".to_owned(), json!("rendering"));
        fields.insert("percent".to_owned(), json!(ready * 100 / total));
    }
}

/// La tige écrite : son fichier, s'il est prêt, et ses clips nommés avec
/// leur raison.
fn stem_of(stem: &Stem, done: Step) -> Value {
    let clips = stem
        .clips
        .iter()
        .map(|(clip, why)| json!({ "clip_id": text(*clip), "reason": why.name() }));
    json!({
        "file": stem.piece.file.to_string_lossy(),
        "ready": done == Step::Ready,
        "clips": clips.collect::<Vec<_>>(),
    })
}

/// Les morceaux de l'image écrits, dans l'ordre.
fn pieces_of(take: &Take, made: &Made) -> Value {
    let pieces = take
        .shards
        .iter()
        .zip(&made.pieces)
        .map(|(shard, step)| {
            let (start, end) = take.span(shard);
            let mut piece = Map::new();
            piece.insert("file".to_owned(), json!(shard.piece.file.to_string_lossy()));
            time::write(&mut piece, "start", start);
            time::write(&mut piece, "end", end);
            piece.insert("ready".to_owned(), json!(*step == Step::Ready));
            Value::Object(piece)
        })
        .collect();
    Value::Array(pieces)
}

/// Les sources écrites : le média, et le fichier une fois décodé.
fn sources_of(sources: &[Source]) -> Value {
    let written = sources.iter().map(|(media, file)| {
        let mut source = Map::new();
        source.insert("media_id".to_owned(), json!(text(*media)));
        source.insert("ready".to_owned(), json!(file.is_some()));
        if let Some(file) = file {
            source.insert("file".to_owned(), json!(file.to_string_lossy()));
        }
        Value::Object(source)
    });
    Value::Array(written.collect())
}
