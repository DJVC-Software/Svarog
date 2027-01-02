//! L'image du moniteur (SV-357) : `preview`, op `frame`, à l'instant que la
//! tête de lecture vise, et l'image de sa réponse décodée en pixels RVBA.
//!
//! En attache enfant, l'échange ouvre le projet puis le referme autour de
//! l'outil, aux règles de la lecture (`read.rs`) ; sur le serveur partagé,
//! il lit ce que le processus tient, sans rien ouvrir.
//!
//! **Taille `medium`** : 960 pixels de large sur la timeline, assez pour un
//! moniteur, et une image qui tient sous le plafond de l'outil.
//!
//! **Le décodage se fait ici**, sur le runtime de l'attache, jamais sur le
//! fil de la fenêtre : le WebP d'ordinaire, le PNG quand le ffmpeg du
//! serveur n'écrit pas le WebP (`crates/mcp/src/tools/preview.rs`). Une
//! image qui ne se décode pas, ou dont les dimensions ne sont pas celles
//! que la réponse annonce, est une réponse qui ne se lit pas.

use std::io::Cursor;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmcp::model::{CallToolRequestParams, CallToolResult, JsonObject};
use rmcp::service::{Peer, RoleClient};
use serde::Deserialize;
use serde::de::IgnoredAny;
use serde_json::Value;
use svarog_timeline::Timecode;

use super::decode::{self, Failure};
use super::read::{call, close, opened};
use crate::domain::{Delivery, ProjectPath, Shot};

/// Ce que la réponse de `preview` dit de l'image, hors de l'image.
#[derive(Deserialize)]
struct Seen {
    at: Timecode,
    width: u32,
    height: u32,
}

/// L'instant d'une image, et le bloc dont le contenu se regarde (SV-551).
pub(super) type Aimed = (Timecode, Option<String>);

/// L'image de `at`, sur le projet que le processus tient.
pub(super) async fn shared(peer: &Peer<RoleClient>, at: Aimed) -> Delivery {
    framed(shoot(peer, at).await)
}

/// Le projet de `path` ouvert, l'image de `at` rendue, puis le projet
/// refermé.
pub(super) async fn own(peer: &Peer<RoleClient>, path: &ProjectPath, at: Aimed) -> Delivery {
    match opened(peer, path).await {
        Ok(_) => {}
        // Illisible, l'ouverture a peut-être ouvert : le projet est refermé,
        // et le constat va au moniteur — `read::abandon` le rendrait au
        // bureau, qui n'attend pas cette réponse, et le moniteur resterait
        // en vol (SV-358).
        Err(Failure::Unexpected) => {
            let failure = match call::<IgnoredAny>(peer, close()).await {
                Err(Failure::Lost) => Failure::Lost,
                _ => Failure::Unexpected,
            };
            return framed(Err(failure));
        }
        Err(failure) => return framed(Err(failure)),
    }
    let shot = shoot(peer, at).await;
    if let Err(Failure::Lost) = shot {
        return Delivery::Lost;
    }
    match (shot, call::<IgnoredAny>(peer, close()).await) {
        (_, Err(Failure::Lost)) => Delivery::Lost,
        (Err(failure), _) | (Ok(_), Err(failure)) => framed(Err(failure)),
        (Ok(shot), Ok(IgnoredAny)) => framed(Ok(shot)),
    }
}

/// La réponse remise au moniteur : un serveur perdu l'est pour tout le
/// modèle, le reste ne regarde que le moniteur.
fn framed(shot: Result<Shot, Failure>) -> Delivery {
    match shot {
        Ok(shot) => Delivery::Framed(Ok(shot)),
        Err(failure) => failure
            .said()
            .map_or(Delivery::Lost, |said| Delivery::Framed(Err(said))),
    }
}

/// `preview` à l'instant `at`, dans le bloc nommé s'il en est un, et son
/// image décodée.
async fn shoot(peer: &Peer<RoleClient>, (at, block): Aimed) -> Result<Shot, Failure> {
    let mut arguments = JsonObject::from_iter([
        ("op".to_owned(), Value::from("frame")),
        (
            "at".to_owned(),
            Value::from(format!("{}/{}", at.num(), at.den())),
        ),
        ("size".to_owned(), Value::from("medium")),
    ]);
    if let Some(block) = block {
        arguments.insert("block".to_owned(), Value::from(block));
    }
    shot(peer, arguments).await
}

/// `preview` sur `arguments`, et son image décodée : celle du moniteur, ou
/// celle d'un média seul pour la bande d'un clip (`glance.rs`, SV-395).
pub(super) async fn shot(peer: &Peer<RoleClient>, arguments: JsonObject) -> Result<Shot, Failure> {
    let request = CallToolRequestParams::new("preview").with_arguments(arguments);
    let result = peer
        .call_tool(request)
        .await
        .map_err(|error| decode::failed(&error))?;
    let seen: Seen = decode::answer(Ok(result.clone()))?;
    let rgba = picture(&result).ok_or(Failure::Unexpected)?;
    let expected = usize::try_from(u64::from(seen.width) * u64::from(seen.height) * 4);
    if expected.ok() != Some(rgba.len()) {
        return Err(Failure::Unexpected);
    }
    Ok(Shot {
        at: seen.at,
        width: seen.width,
        height: seen.height,
        rgba,
    })
}

/// Les pixels RVBA du premier bloc image de `result`.
fn picture(result: &CallToolResult) -> Option<Vec<u8>> {
    let image = result.content.iter().find_map(|block| block.as_image())?;
    let bytes = STANDARD.decode(&image.data).ok()?;
    match image.mime_type.as_str() {
        "image/webp" => webp(&bytes),
        "image/png" => png(&bytes),
        _ => None,
    }
}

/// Un WebP décodé en RVBA.
fn webp(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = image_webp::WebPDecoder::new(Cursor::new(bytes)).ok()?;
    let mut buffer = vec![0; decoder.output_buffer_size()?];
    decoder.read_image(&mut buffer).ok()?;
    Some(if decoder.has_alpha() {
        buffer
    } else {
        opaque(&buffer)
    })
}

/// Un PNG décodé en RVBA, ses palettes et ses profondeurs ramenées à huit
/// bits par canal.
fn png(bytes: &[u8]) -> Option<Vec<u8>> {
    let mut decoder = png::Decoder::new(Cursor::new(bytes));
    decoder.set_transformations(png::Transformations::normalize_to_color8());
    let mut reader = decoder.read_info().ok()?;
    let mut buffer = vec![0; reader.output_buffer_size()?];
    let info = reader.next_frame(&mut buffer).ok()?;
    buffer.truncate(info.buffer_size());
    match info.color_type {
        png::ColorType::Rgba => Some(buffer),
        png::ColorType::Rgb => Some(opaque(&buffer)),
        _ => None,
    }
}

/// Des pixels RVB rendus opaques en RVBA.
fn opaque(rgb: &[u8]) -> Vec<u8> {
    let (pixels, _) = rgb.as_chunks::<3>();
    pixels
        .iter()
        .flat_map(|[red, green, blue]| [*red, *green, *blue, u8::MAX])
        .collect()
}
