//! Le plafond de 256 Kio de l'ADR 0007 contre le vrai serveur (SV-149) :
//! une image qui ne tient pas à la meilleure qualité cède jusqu'à tenir,
//! et une image qui ne tient à aucune est refusée, jamais tronquée.
//!
//! **Ce qui pèse ici, c'est le bruit.** Les mires de `just fixtures` sont
//! faites d'aplats : leur trame tient sous le plafond dès la meilleure
//! qualité, et une épreuve faite d'elles ne verrait jamais le plafond. Les
//! médias sont donc écrits ici, sans perte (`machine.rs`) : un gris
//! bruité de 1920 × 1080, regardé en `large`, à sa résolution.
//!
//! **Chaque épreuve vérifie d'abord son cas**, par l'encodeur du port, et
//! jamais par une taille écrite ici : la meilleure qualité dépasse et une
//! moindre tient, ou aucune ne tient. Un poste dont le `libwebp`
//! compresserait autrement le dirait par un témoin qui tombe, au lieu de
//! passer à côté du plafond.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};
use svarog_media::FrameSize;
use svarog_render::Picture;
use svarog_timeline::Timecode;

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{CEILING, Machine, machine};
use crate::test_dir;

/// L'amplitude d'un bruit dont la meilleure qualité dépasse le plafond, et
/// une moindre le tient.
const GIVES_WAY: u32 = 20;

/// L'amplitude d'un bruit qu'aucune qualité ne fait tenir sous le plafond.
const TOO_HEAVY: u32 = 100;

/// La trame de `media` à 1 s, à sa résolution, encodée par l'encodeur du
/// port deux fois : sans plafond, à la meilleure qualité, puis sous le
/// plafond, comme le serveur l'encode.
fn weighed(machine: &Machine, media: &Path) -> Outcome<(Picture, Picture)> {
    let frame = machine.media_frame(media, Timecode::new(1, 1)?, FrameSize::Native)?;
    Ok((
        machine.encoded(&frame, usize::MAX)?,
        machine.encoded(&frame, CEILING)?,
    ))
}

/// Le serveur lancé sous `dir`, un projet ouvert et `media` importé ; ce
/// que l'agent demande pour le voir en `large` à 1 s.
fn looking_at(dir: &Path, media: &Path) -> Outcome<(Agent, Value)> {
    let mut agent = Agent::start(dir)?;
    agent.project(dir)?;
    let media_id = agent.import(media)?;
    let ask = json!({ "op": "frame", "at": "1/1", "media_id": media_id, "size": "large" });
    Ok((agent, ask))
}

/// Une image dont la meilleure qualité dépasse le plafond est rendue à la
/// première qualité qui tient : sous le plafond, à la qualité que la
/// réponse dit, octet pour octet celle que l'encodeur du port rend sous
/// le même plafond.
///
/// Mutation qui la fait tomber : l'encodeur appelé sans plafond
/// (`tools/preview/sight.rs`), qui rend la meilleure qualité, refusée.
#[test]
fn the_quality_gives_way_until_the_image_fits_under_the_ceiling() -> TestResult {
    let Some(machine) = machine("preview_gives_way")? else {
        return Ok(());
    };
    if machine.picture_format().0 != "webp" {
        eprintln!("preview_gives_way : ce ffmpeg n'écrit pas le WebP, le PNG n'a rien à céder");
        return Ok(());
    }
    let dir = test_dir("cede")?;
    let media = machine.noisy(&dir, GIVES_WAY)?;
    let (best, fitted) = weighed(&machine, &media)?;
    let weights = (best.bytes.len(), fitted.bytes.len());
    assert!(
        weights.0 > CEILING,
        "témoin : {weights:?}, la meilleure tient"
    );
    assert!(
        weights.1 <= CEILING,
        "témoin : {weights:?}, aucune ne tient"
    );
    let (mut agent, ask) = looking_at(&dir, &media)?;
    let image = agent.preview(&ask)?;
    assert!(image.bytes == fitted.bytes, "pas l'image du port");
    assert_eq!(image.report["quality"], json!(fitted.quality), "qualité");
    let qualities = (best.quality, fitted.quality);
    assert!(qualities.1 < qualities.0, "qualités {qualities:?}");
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Une image qu'aucune qualité ne fait tenir sous le plafond est refusée
/// par `response_too_large`, qui dit le poids de la plus légère et le
/// plafond, sans aucun bloc image : jamais une image tronquée.
///
/// Mutation qui la fait tomber : la garde du plafond qui ne refuse plus
/// rien (`tools/preview/sight.rs`), et l'image trop lourde qui part.
#[test]
fn an_image_too_heavy_at_every_quality_is_refused_never_truncated() -> TestResult {
    let Some(machine) = machine("preview_too_heavy")? else {
        return Ok(());
    };
    let dir = test_dir("trop-lourde")?;
    let media = machine.noisy(&dir, TOO_HEAVY)?;
    let (_, lightest) = weighed(&machine, &media)?;
    let weight = lightest.bytes.len();
    assert!(weight > CEILING, "témoin : {weight} octets tiennent");
    let (mut agent, ask) = looking_at(&dir, &media)?;
    let result = agent.result("preview", &ask)?;
    assert_eq!(result["isError"], json!(true), "une image a porté");
    let refusal = &result["structuredContent"];
    assert_eq!(refusal["code"], "response_too_large", "{refusal}");
    let said = json!({ "bytes": weight, "maximum": 262_144 });
    assert_eq!(refusal["details"], said, "{refusal}");
    let blocks = result["content"].as_array().ok_or("contenu absent")?;
    let images = blocks.iter().filter(|block| block["type"] == "image");
    assert_eq!(images.count(), 0, "un bloc image dans un refus");
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
