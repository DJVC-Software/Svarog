//! Les silences de la voix d'un clip (SV-429) : `media_analyze` op
//! `silences` sur la part du média que le clip joue, au niveau choisi, au
//! plus court de ce que la fenêtre laisse régler. En attache enfant,
//! l'échange ouvre le projet puis le referme, comme une description
//! (`describe.rs`) ; sur le serveur partagé, il lit ce que le processus
//! tient, sans rien ouvrir.

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use svarog_timeline::{TimeRange, Timecode};

use super::decode::Failure;
use super::read::{self, call, close, opened};
use crate::domain::{Delivery, Hush, Hushed, ProjectPath, SHORTEST};

/// Les deux colonnes de la réponse, dont seuls les rationnels se lisent.
#[derive(Deserialize)]
struct Found {
    starts: Vec<Timecode>,
    ends: Vec<Timecode>,
}

/// `hush`, sur le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, hush: &Hush) -> Delivery {
    match silences(peer, hush).await {
        Ok(silences) => hushed(hush, silences),
        Err(failure) => failure.into(),
    }
}

/// Le projet de `path` ouvert, `hush` cherché, puis le projet refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, hush: &Hush) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        Err(Failure::Unexpected) => return read::abandon(peer, Failure::Unexpected).await,
        // Refusée, l'ouverture n'a rien ouvert ; perdue, personne n'écoute.
        Err(failure) => return failure.into(),
    }
    let found = silences(peer, hush).await;
    if let Err(Failure::Lost) = found {
        return Delivery::Lost;
    }
    match (found, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => failure.into(),
        (Ok(silences), Ok(IgnoredAny)) => hushed(hush, silences),
    }
}

/// `media_analyze` op `silences`, et les intervalles qu'il rend ; deux
/// colonnes de longueurs différentes, ou un silence vide, sont une
/// réponse qui ne se lit pas.
async fn silences(peer: &Peer<RoleClient>, hush: &Hush) -> Result<Vec<TimeRange>, Failure> {
    let source = hush.source;
    let range = JsonObject::from_iter([
        ("start".to_owned(), rational(source.start())),
        ("duration".to_owned(), rational(source.duration())),
    ]);
    let arguments = JsonObject::from_iter([
        ("op".to_owned(), Value::from("silences")),
        ("media_id".to_owned(), Value::from(hush.media.as_str())),
        ("range".to_owned(), Value::Object(range)),
        ("threshold_db".to_owned(), Value::from(hush.level)),
        (
            "min_duration".to_owned(),
            Value::from(format!("{}/{}", SHORTEST.0, SHORTEST.1)),
        ),
    ]);
    let request = CallToolRequestParams::new("media_analyze").with_arguments(arguments);
    let Found { starts, ends } = call(peer, request).await?;
    if starts.len() != ends.len() {
        return Err(Failure::Unexpected);
    }
    starts
        .into_iter()
        .zip(ends)
        .map(|(start, end)| {
            let duration = end.checked_sub(start).map_err(|_| Failure::Unexpected)?;
            TimeRange::new(start, duration).map_err(|_| Failure::Unexpected)
        })
        .collect()
}

fn rational(at: Timecode) -> Value {
    Value::from(format!("{}/{}", at.num(), at.den()))
}

fn hushed(hush: &Hush, silences: Vec<TimeRange>) -> Delivery {
    Delivery::Hushed(Hushed {
        clip: hush.clip.clone(),
        silences,
    })
}
