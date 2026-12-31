//! `timeline_inspect` avec `chapters` (SV-448) : les chapitres `YouTube`
//! des marqueurs nommés, à la place de la page.
//!
//! La liste est celle du domaine
//! ([`youtube_chapters`](svarog_timeline::youtube_chapters)) : la fenêtre
//! copie la même, mot pour mot. Ce qui empêcherait `YouTube` de l'afficher
//! part en `warnings`, un code par règle ; la liste est rendue quand même.

use serde_json::{Map, Value, json};
use svarog_timeline::{ChapterWarning, Timecode, Timeline, youtube_chapters};

use crate::error::ToolError;
use crate::tools::time;

use super::render;

/// Les chapitres de `timeline` : chacun son instant et son titre, le texte
/// à coller, et les avertissements.
///
/// # Errors
///
/// `response_too_large` si la liste pèse plus que le budget d'une réponse.
pub(super) fn answer(timeline: &Timeline) -> Result<Value, ToolError> {
    let marks = timeline
        .markers()
        .iter()
        .map(|marker| (marker.at, marker.label.as_str()));
    let listed = youtube_chapters(marks, timeline.duration());
    let chapters: Vec<Value> = listed
        .chapters
        .iter()
        .map(|chapter| {
            let mut fields = Map::new();
            if let Ok(at) = Timecode::new(chapter.second, 1) {
                time::write(&mut fields, "at", at);
            }
            fields.insert("title".to_owned(), json!(chapter.title));
            Value::Object(fields)
        })
        .collect();
    let warnings: Vec<Value> = listed.warnings.iter().map(warning).collect();
    let mut fields = Map::new();
    fields.insert("chapters".to_owned(), Value::Array(chapters));
    fields.insert("text".to_owned(), json!(listed.text));
    fields.insert("warnings".to_owned(), Value::Array(warnings));
    render::measured(fields)
}

/// Un avertissement : son code, son message en clair, ce qu'il nomme.
fn warning(warning: &ChapterWarning) -> Value {
    match warning {
        ChapterWarning::TooFew { count } => json!({
            "code": "too_few_chapters",
            "message": warning.to_string(),
            "count": count,
        }),
        ChapterWarning::TooShort { title, seconds } => json!({
            "code": "short_chapter",
            "message": warning.to_string(),
            "title": title,
            "seconds": seconds,
        }),
    }
}
