//! Un coup d'œil de la timeline (SV-395) : l'image d'un média seul à un
//! instant de sa source, `preview` taille `small`, ses pics audio,
//! `media_analyze` op `waveform`, ou ses temps forts, op `beats` (SV-432).
//! En attache enfant, l'échange ouvre le projet puis le referme autour de
//! l'outil, comme l'image du moniteur (`frame.rs`) ; sur le serveur
//! partagé, il lit ce que le processus tient.
//!
//! **Taille `small`** : 320 colonnes, la plus petite que l'outil rende ;
//! une case de la bande en montre moins de cent.

use rmcp::model::{CallToolRequestParams, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use svarog_timeline::Timecode;

use super::decode::Failure;
use super::frame::shot;
use super::read::{call, close, opened};
use crate::domain::{Delivery, Glance, Peak, ProjectPath, Sight};

/// Les temps et les temps forts de `media_analyze`, op `beats`.
#[derive(Deserialize)]
struct Beaten {
    beats: Vec<Timecode>,
    bars: Vec<Timecode>,
}

/// Les pics de `media_analyze`, en trois colonnes de millièmes.
#[derive(Deserialize)]
struct Analyzed {
    peaks: Columns,
}

#[derive(Deserialize)]
struct Columns {
    min: Vec<f32>,
    max: Vec<f32>,
    rms: Vec<f32>,
}

/// `glance`, sur le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, glance: &Glance) -> Delivery {
    glanced(look(peer, glance).await)
}

/// Le projet de `path` ouvert, `glance` regardé, puis le projet refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, glance: &Glance) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        // Illisible, l'ouverture a peut-être ouvert : le projet est refermé,
        // et le constat va à la timeline, comme pour le moniteur.
        Err(Failure::Unexpected) => {
            let failure = match call::<IgnoredAny>(peer, close()).await {
                Err(Failure::Lost) => Failure::Lost,
                _ => Failure::Unexpected,
            };
            return glanced(Err(failure));
        }
        Err(failure) => return glanced(Err(failure)),
    }
    let seen = look(peer, glance).await;
    if let Err(Failure::Lost) = seen {
        return Delivery::Lost;
    }
    match (seen, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => glanced(Err(failure)),
        (Ok(seen), Ok(IgnoredAny)) => glanced(Ok(seen)),
    }
}

/// La réponse remise : un serveur perdu l'est pour tout le modèle, le reste
/// ne regarde que la timeline.
fn glanced(seen: Result<Sight, Failure>) -> Delivery {
    match seen {
        Ok(seen) => Delivery::Glanced(Ok(seen)),
        Err(failure) => failure
            .said()
            .map_or(Delivery::Lost, |said| Delivery::Glanced(Err(said))),
    }
}

/// L'outil que `glance` demande, et ce qu'il a rendu.
async fn look(peer: &Peer<RoleClient>, glance: &Glance) -> Result<Sight, Failure> {
    match glance {
        Glance::Still { media, at } => {
            let arguments = JsonObject::from_iter([
                ("op".to_owned(), Value::from("frame")),
                ("media_id".to_owned(), Value::from(media.as_str())),
                (
                    "at".to_owned(),
                    Value::from(format!("{}/{}", at.num(), at.den())),
                ),
                ("size".to_owned(), Value::from("small")),
            ]);
            shot(peer, arguments).await.map(Sight::Still)
        }
        Glance::Wave { media, buckets } => {
            let arguments = JsonObject::from_iter([
                ("op".to_owned(), Value::from("waveform")),
                ("media_id".to_owned(), Value::from(media.as_str())),
                ("buckets".to_owned(), Value::from(*buckets)),
            ]);
            let request = CallToolRequestParams::new("media_analyze").with_arguments(arguments);
            let Analyzed { peaks } = call(peer, request).await?;
            peaks_of(peaks).map(Sight::Wave)
        }
        Glance::Bars { media } | Glance::Beats { media } => {
            let every = matches!(glance, Glance::Beats { .. });
            let arguments = JsonObject::from_iter([
                ("op".to_owned(), Value::from("beats")),
                ("media_id".to_owned(), Value::from(media.as_str())),
            ]);
            let request = CallToolRequestParams::new("media_analyze").with_arguments(arguments);
            let Beaten { beats, bars } = call(peer, request).await?;
            Ok(Sight::Bars(if every { beats } else { bars }))
        }
    }
}

/// Les trois colonnes en pics, en millièmes ; des colonnes de longueurs
/// différentes sont une réponse qui ne se lit pas.
fn peaks_of(columns: Columns) -> Result<Vec<Peak>, Failure> {
    let Columns { min, max, rms } = columns;
    if min.len() != max.len() || min.len() != rms.len() {
        return Err(Failure::Unexpected);
    }
    let rows = min.into_iter().zip(max).zip(rms);
    Ok(rows
        .map(|((min, max), rms)| Peak {
            min: thousandths(min),
            max: thousandths(max),
            rms: thousandths(rms),
        })
        .collect())
}

#[expect(
    clippy::cast_possible_truncation,
    reason = "le cast d'un flottant sature : un pic au-delà de ±32 fois la pleine échelle n'existe pas"
)]
fn thousandths(amplitude: f32) -> i16 {
    (amplitude * 1_000.0).round() as i16
}
