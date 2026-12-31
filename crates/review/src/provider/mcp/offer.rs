//! Ce que Svarog lit des outils d'un serveur MCP : lesquels rendent du
//! texte, un son ou une image, comment leur poser une demande, et ce que
//! leur réponse porte.
//!
//! **La sorte d'un outil se devine à ses mots.** MCP ne dit pas ce qu'un
//! outil rend avant qu'on l'appelle : son nom, son titre et sa
//! description sont tout ce qu'on lit. Les mots les plus précis passent
//! d'abord (« musique » avant « voix », « bruitage » avant « son ») ; un
//! outil sans aucun de ces mots n'est pas retenu.

use base64::Engine as _;
use rmcp::model::{CallToolResult, ContentBlock, ResourceContents, Tool};
use serde_json::{Map, Value};

use super::super::error::ProviderError;
use super::super::kind::{Ask, Capability, Made, Media};
use super::super::port::{Offered, Takes};

/// Les mots de chaque sorte, du plus précis au plus vague.
const WORDS: [(Capability, &[&str]); 5] = [
    (Capability::Music, &["music", "musique", "song", "chanson"]),
    (
        Capability::Effect,
        &[
            "sound effect",
            "sound_effect",
            "sfx",
            "bruitage",
            "sound-generation",
        ],
    ),
    (
        Capability::Voice,
        &["speech", "tts", "voice", "voix", "speak", "narrat"],
    ),
    (
        Capability::Image,
        &["image", "picture", "photo", "illustration", "dessin"],
    ),
    (
        Capability::Text,
        &[
            "text", "texte", "write", "écri", "chat", "complet", "rédig", "caption",
        ],
    ),
];

/// Les champs où une demande pose son texte, dans l'ordre essayé.
const PROMPT_FIELDS: [&str; 6] = ["prompt", "text", "input", "query", "description", "message"];
/// Les champs d'une voix, dans l'ordre essayé.
const VOICE_FIELDS: [&str; 2] = ["voice_id", "voice"];
/// Le champ d'une durée, en secondes.
const DURATION_FIELD: &str = "duration_seconds";
/// Les champs où un son d'exemple se donne par son chemin (SV-472).
const REFERENCE_FIELDS: [&str; 5] = [
    "reference",
    "reference_audio",
    "reference_path",
    "audio_path",
    "audio_file",
];

/// Les outils retenus parmi `tools`.
pub(crate) fn offered(tools: &[Tool]) -> Vec<Offered> {
    tools
        .iter()
        .filter_map(|tool| {
            let title = tool.title.clone().unwrap_or_else(|| tool.name.to_string());
            let said = format!(
                "{} {title} {}",
                tool.name,
                tool.description.as_deref().unwrap_or_default()
            )
            .to_lowercase();
            let capability = WORDS
                .iter()
                .find(|(_, words)| words.iter().any(|word| said.contains(word)))?
                .0;
            Some(Offered {
                name: tool.name.to_string(),
                title,
                capability,
                takes: takes(&tool.input_schema),
            })
        })
        .collect()
}

/// La sorte que `ask` attend.
pub(crate) const fn capability(ask: &Ask) -> Capability {
    match ask {
        Ask::Text(_) => Capability::Text,
        Ask::Sound(sound) => sound.kind,
        Ask::Image(_) => Capability::Image,
    }
}

/// Les champs du schéma `schema`.
fn fields(schema: &Map<String, Value>) -> Map<String, Value> {
    schema
        .get("properties")
        .and_then(Value::as_object)
        .cloned()
        .unwrap_or_default()
}

/// Ce que l'outil au schéma `schema` laisse régler.
pub(crate) fn takes(schema: &Map<String, Value>) -> Takes {
    let fields = fields(schema);
    Takes {
        voice: first(&fields, &VOICE_FIELDS).is_some(),
        duration: fields.contains_key(DURATION_FIELD),
        reference: first(&fields, &REFERENCE_FIELDS).is_some(),
    }
}

/// Les arguments de `ask` pour un outil au schéma `schema` : le texte dans
/// le premier champ connu, la voix, la durée et l'exemple là où le schéma
/// en a.
pub(crate) fn arguments(schema: &Map<String, Value>, ask: &Ask) -> Map<String, Value> {
    let fields = &fields(schema);
    let prompt = match ask {
        Ask::Text(text) => &text.prompt,
        Ask::Sound(sound) => &sound.prompt,
        Ask::Image(image) => &image.prompt,
    };
    let mut arguments = Map::new();
    let field = PROMPT_FIELDS
        .iter()
        .find(|field| fields.contains_key(**field))
        .map_or("prompt", |field| *field);
    arguments.insert(field.into(), Value::String(prompt.clone()));
    if let Ask::Sound(sound) = ask {
        if let (Some(voice), Some(field)) = (&sound.voice, first(fields, &VOICE_FIELDS)) {
            arguments.insert(field.into(), Value::String(voice.clone()));
        }
        if let (Some(millis), true) = (sound.millis, fields.contains_key(DURATION_FIELD)) {
            arguments.insert(DURATION_FIELD.into(), (f64::from(millis) / 1000.0).into());
        }
        if let (Some(path), Some(field)) = (&sound.reference, first(fields, &REFERENCE_FIELDS)) {
            let path = path.to_string_lossy().into_owned();
            arguments.insert(field.into(), Value::String(path));
        }
    }
    arguments
}

/// Le premier de `names` que `fields` porte.
fn first<'a>(fields: &Map<String, Value>, names: &[&'a str]) -> Option<&'a str> {
    names
        .iter()
        .copied()
        .find(|name| fields.contains_key(*name))
}

/// Ce que `result` rend, de la sorte `capability`.
pub(crate) fn decoded(
    result: &CallToolResult,
    capability: Capability,
) -> Result<Made, ProviderError> {
    let texts: Vec<&str> = result
        .content
        .iter()
        .filter_map(|block| block.as_text().map(|text| text.text.as_str()))
        .collect();
    if result.is_error.unwrap_or(false) {
        return Err(ProviderError::Refused {
            status: 0,
            said: texts.join("\n").chars().take(300).collect(),
        });
    }
    match capability {
        Capability::Text => Ok(Made::Text(texts.join("\n"))),
        Capability::Image => media(result, "image/").map(Made::Image),
        Capability::Voice | Capability::Effect | Capability::Music => {
            media(result, "audio/").map(Made::Sound)
        }
    }
}

/// Le premier fichier de `result` dont le type commence par `family`.
fn media(result: &CallToolResult, family: &str) -> Result<Media, ProviderError> {
    let found = result.content.iter().find_map(|block| {
        let (data, mime) = match block {
            ContentBlock::Image(image) => (&image.data, &image.mime_type),
            ContentBlock::Audio(audio) => (&audio.data, &audio.mime_type),
            ContentBlock::Resource(embedded) => match &embedded.resource {
                ResourceContents::BlobResourceContents {
                    blob,
                    mime_type: Some(mime),
                    ..
                } => (blob, mime),
                _ => return None,
            },
            _ => return None,
        };
        mime.starts_with(family).then_some((data, mime))
    });
    let (data, mime) = found.ok_or_else(|| {
        ProviderError::Unreadable(format!("aucun fichier {family}* dans la réponse"))
    })?;
    let bytes = base64::engine::general_purpose::STANDARD
        .decode(data)
        .map_err(|error| ProviderError::Unreadable(error.to_string()))?;
    Ok(Media {
        bytes,
        mime: mime.clone(),
    })
}
