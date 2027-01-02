//! La lecture du montage (SV-366) : `preview` op `play` depuis la tête de
//! lecture, et ce que sa réponse dit des morceaux à lire et de leur rendu
//! (SV-454).
//!
//! En attache enfant, l'échange ouvre le projet puis le referme autour de
//! l'outil, aux règles de la lecture (`read.rs`), comme l'image du
//! moniteur : le rendu mis en file continue après la fermeture, sur son
//! instantané. Sur le serveur partagé, il lit ce que le processus tient.
//!
//! **Le son se mixe ici** (SV-469) : l'op est demandée `live`, et la
//! réponse donne les sources décodées et la tige, pas un son entier.
//!
//! **Les titres se dessinent ici** (SV-470) : l'op est demandée
//! `live_text`, ses morceaux sont rendus sans les calques que la fenêtre
//! pose elle-même, et la réponse nomme ceux qu'elle garde (`texts`).
//!
//! **Les sous-titres se dessinent ici** (SV-479) : les répliques que la
//! fenêtre ne sait pas dessiner partent avec l'op (`subtitle_cues`), et
//! la réponse nomme celles que les morceaux incrustent (`subtitles`).
//!
//! **Une réponse se lit entière ou pas du tout** : un état inconnu, une
//! réponse sans sa durée, ses dimensions, ses sources ou ses morceaux,
//! est une réponse qui ne se lit pas.

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use svarog_timeline::Timecode;

use super::decode::Failure;
use super::read::{call, close, opened};
use crate::domain::{Delivery, Fallback, Piece, Played, ProjectPath, Reel, Served, Source, Stem};

/// La réponse de l'op `play`.
#[derive(Deserialize)]
struct Answer {
    status: String,
    percent: Option<u8>,
    duration: Timecode,
    width: u32,
    height: u32,
    sources: Vec<SourceWire>,
    #[serde(default)]
    stem: Option<StemWire>,
    /// Absents d'un serveur d'avant SV-470, qui rend tous les titres.
    #[serde(default)]
    texts: Option<Vec<TextWire>>,
    /// Les répliques que les morceaux incrustent (SV-479).
    #[serde(default)]
    subtitles: Option<SubtitlesWire>,
    pieces: Vec<Shard>,
}

/// Un calque que le serveur garde dans l'image.
#[derive(Deserialize)]
struct TextWire {
    layer_id: String,
    reason: String,
}

/// Les répliques que le serveur incruste.
#[derive(Deserialize)]
struct SubtitlesWire {
    cues: Vec<usize>,
}

/// Une source de la réponse.
#[derive(Deserialize)]
struct SourceWire {
    media_id: String,
    #[serde(default)]
    file: Option<String>,
}

/// La tige de la réponse.
#[derive(Deserialize)]
struct StemWire {
    file: String,
    ready: bool,
    clips: Vec<FallbackWire>,
}

/// Un clip de la tige.
#[derive(Deserialize)]
struct FallbackWire {
    clip_id: String,
    reason: String,
}

/// Un morceau de la réponse.
#[derive(Deserialize)]
struct Shard {
    file: String,
    start: Timecode,
    end: Timecode,
    ready: bool,
}

/// Ce que la lecture demande : l'instant d'où lire, les répliques que
/// la fenêtre ne dessine pas, et le bloc ouvert dont le contenu se lit
/// (SV-551).
pub(super) type Asked = (Timecode, Option<Served>, Option<String>);

/// L'op `play` depuis `from` sur le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, asked: Asked) -> Delivery {
    delivered(ask(peer, asked).await)
}

/// Le projet de `path` ouvert, l'op `play` que `asked` demande, puis le
/// projet refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, asked: Asked) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        // Illisible, l'ouverture a peut-être ouvert : le projet est refermé.
        Err(Failure::Unexpected) => {
            let failure = match call::<IgnoredAny>(peer, close()).await {
                Err(Failure::Lost) => Failure::Lost,
                _ => Failure::Unexpected,
            };
            return delivered(Err(failure));
        }
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return delivered(Err(failure)),
    }
    let asked = ask(peer, asked).await;
    if let Err(Failure::Lost) = asked {
        return Delivery::Lost;
    }
    match (asked, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => delivered(Err(failure)),
        (Ok(played), Ok(IgnoredAny)) => delivered(Ok(played)),
    }
}

/// `preview` op `play` que `asked` demande, et ce qu'il dit.
async fn ask(peer: &Peer<RoleClient>, (from, served, block): Asked) -> Result<Played, Failure> {
    let from = format!("{}/{}", from.num(), from.den());
    let mut arguments = JsonObject::from_iter([
        ("op".to_owned(), Value::from("play")),
        ("from".to_owned(), Value::from(from)),
        ("live".to_owned(), Value::from(true)),
        ("live_text".to_owned(), Value::from(true)),
    ]);
    if let Some(served) = served {
        arguments.insert("subtitle_language".to_owned(), Value::from(served.language));
        arguments.insert("subtitle_cues".to_owned(), Value::from(served.cues));
    }
    if let Some(block) = block {
        arguments.insert("block".to_owned(), Value::from(block));
    }
    let request = CallToolRequestParams::new("preview").with_arguments(arguments);
    played(call::<Answer>(peer, request).await?)
}

/// Les calques que le serveur garde dans l'image, et pourquoi (SV-470).
fn kept(texts: Vec<TextWire>) -> Vec<Fallback> {
    let kept = texts.into_iter().map(|text| Fallback {
        clip: text.layer_id,
        reason: text.reason,
    });
    kept.collect()
}

/// Ce que `answer` dit de la lecture.
fn played(answer: Answer) -> Result<Played, Failure> {
    let percent = match answer.status.as_str() {
        "rendering" => answer.percent,
        "ready" => None,
        _ => return Err(Failure::Unexpected),
    };
    let pieces = answer.pieces.into_iter().map(|shard| Piece {
        file: shard.file,
        start: shard.start,
        end: shard.end,
        ready: shard.ready,
    });
    let sources = answer.sources.into_iter().map(|source| Source {
        media: source.media_id,
        file: source.file,
    });
    let stem = answer.stem.map(|stem| Stem {
        file: stem.file,
        ready: stem.ready,
        clips: stem
            .clips
            .into_iter()
            .map(|clip| Fallback {
                clip: clip.clip_id,
                reason: clip.reason,
            })
            .collect(),
    });
    let reel = Reel {
        pieces: pieces.collect(),
        sources: sources.collect(),
        stem,
        texts: answer.texts.map(kept),
        captions: answer.subtitles.map(|it| it.cues).unwrap_or_default(),
        duration: answer.duration,
        width: answer.width,
        height: answer.height,
    };
    Ok(Played { reel, percent })
}

/// La réponse remise à la lecture : un serveur perdu l'est pour tout le
/// modèle, le reste ne regarde que la lecture.
fn delivered(answer: Result<Played, Failure>) -> Delivery {
    match answer {
        Ok(played) => Delivery::Played(Ok(played)),
        Err(failure) => failure
            .said()
            .map_or(Delivery::Lost, |said| Delivery::Played(Err(said))),
    }
}
