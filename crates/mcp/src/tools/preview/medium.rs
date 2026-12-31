//! Ce qu'un média laisse voir, jugé sous le verrou du projet sur ce que son
//! index en sait, avant que le moteur ne soit demandé (SV-149) : un flux
//! vidéo, un instant dans sa durée, et la trame qui contient cet instant.
//!
//! **Deux refus, deux codes.** [`FrameSource`](svarog_media::FrameSource)
//! refuse sous la même variante, `unsupported`, un média sans image et un
//! instant hors de sa durée ; or l'agent ne corrige pas la même chose — il
//! change de média dans le premier cas, d'instant dans le second —, et
//! l'ADR 0007 veut qu'il réagisse au code. Le média sans image garde
//! `unsupported`, sous le message du domaine ; l'instant hors durée a le
//! sien, `instant_outside_media`, comme la timeline a
//! `range_outside_timeline`. L'index porte la durée et les flux que la
//! sonde a lus à l'import : rien n'est lancé pour refuser, et le moteur —
//! la sonde du poste — n'est pas bâti pour un appel qui ne peut pas porter.
//!
//! **L'instant se cale sur la trame qui le contient**, sur la grille de la
//! cadence sondée, ancrée au début du média : la trame d'avant, comme sur
//! la timeline (`render/src/compile/single.rs`). Sans calage, l'image d'un
//! instant pris entre deux trames serait celle d'après — la recherche de
//! ffmpeg garde la première trame qui ne le précède pas —, et la réponse
//! dirait l'instant demandé d'une trame qui commence plus tard :
//! `the_image_of_a_medium_is_its_frame_containing_the_instant`
//! (`cmd/svarog-mcp/tests/preview/medium.rs`) le rejoue. L'instant calé
//! est celui qu'on demande à `FrameSource`, et celui que la réponse dit.

use serde_json::json;
use svarog_media::{Error as MediaError, MediaEntry, Stream};
use svarog_timeline::{FrameRate, MediaId, Timecode};

use crate::error::adapter::INSTANT_OUTSIDE_MEDIA;
use crate::error::{ToolError, text, tool_error};

/// L'instant de `entry` que l'appel regarde : `at` calé sur la trame de
/// sa source qui le contient.
///
/// # Errors
///
/// `unsupported` pour un média sans flux vidéo ; `instant_outside_media`
/// pour un instant négatif ou qui atteint sa durée ; `overflow` si le
/// calage sort des entiers du domaine.
pub(super) fn instant(
    id: MediaId,
    entry: &MediaEntry,
    at: Timecode,
) -> Result<Timecode, ToolError> {
    let rate = video_rate(entry)?;
    let duration = entry.info.duration;
    if at.num() < 0 || at >= duration {
        let message = format!("instant {at} hors du média, qui dure {duration}");
        return Err(tool_error(INSTANT_OUTSIDE_MEDIA, message)
            .with_details(json!({ "media_id": text(id) })));
    }
    let frame = at.frame_containing(rate)?;
    Ok(Timecode::from_frames(frame, rate)?)
}

/// La cadence du premier flux vidéo, celui que `FrameSource` décode.
fn video_rate(entry: &MediaEntry) -> Result<FrameRate, ToolError> {
    let rate = entry.info.streams.iter().find_map(|stream| match stream {
        Stream::Video { frame_rate, .. } => Some(*frame_rate),
        Stream::Audio { .. } | Stream::Subtitle { .. } => None,
    });
    rate.ok_or_else(|| {
        // Le refus que `FrameSource` rendrait, mot pour mot, sans lancer
        // la sonde qui le trouverait.
        ToolError::from(MediaError::Unsupported {
            path: entry.path.clone(),
            reason: "aucun flux vidéo".to_owned(),
        })
    })
}
