//! L'image d'un média seul, sans montage, contre le vrai serveur : celle
//! que `FrameSource` rend de sa source, à l'instant de la trame qui
//! contient l'instant demandé. Ses refus se jugent avant le moteur, et
//! s'éprouvent sans ffmpeg (`crates/mcp/src/tools/preview/tests.rs`).

use std::fs;

use serde_json::json;
use svarog_media::FrameSize;
use svarog_timeline::Timecode;

use crate::agent::Agent;
use crate::client::TestResult;
use crate::machine::{fixture, machine};
use crate::{FIXTURE, test_dir};

/// L'image d'un média est celle que `FrameSource` rend de sa source au
/// même instant, encodée de même — à 7 s, hors de la timeline de 4 s mais
/// dans les dix secondes du média : c'est bien le média seul qu'on voit.
///
/// Mutation qui la fait tomber : `medium` lu dans la classe des vignettes
/// (`tools/preview/params.rs`).
#[test]
fn the_image_of_a_medium_is_the_one_its_frame_source_gives() -> TestResult {
    let Some(machine) = machine("preview_medium")? else {
        return Ok(());
    };
    let dir = test_dir("media")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    let media_id = agent.montage(&dir, &media, 4)?;
    let ask = json!({ "op": "frame", "at": "7/1", "media_id": media_id, "size": "medium" });
    let image = agent.preview(&ask)?;
    assert_eq!(image.report["media_id"], json!(media_id));
    assert_eq!(image.report["at_display"], "00:00:07.000");
    let sourced = machine.media_image(&media, Timecode::new(7, 1)?, FrameSize::Proxy)?;
    assert!(
        image.bytes == sourced.bytes,
        "l'image reçue n'est pas celle de FrameSource"
    );
    let next = machine.media_image(&media, Timecode::new(176, 25)?, FrameSize::Proxy)?;
    assert!(
        next.bytes != sourced.bytes,
        "deux trames voisines, une seule image"
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Un instant pris entre deux trames d'un média se cale sur celle qui le
/// contient, comme sur la timeline : à 7,010 s sur la fixture à 25 i/s, la
/// réponse dit 7 s, et l'image est celle que `FrameSource` rend à 7 s.
///
/// Le témoin : `FrameSource` interrogé à 7,010 s même rend une autre
/// image — celle de la trame d'après, que la recherche de ffmpeg garde.
/// Sans calage, la réponse dirait 7,010 s d'une image de 7,04 s.
///
/// Mutation qui la fait tomber : l'instant demandé tel quel, sans calage
/// (`tools/preview/medium.rs`).
#[test]
fn the_image_of_a_medium_is_its_frame_containing_the_instant() -> TestResult {
    let Some(machine) = machine("preview_medium_aligned")? else {
        return Ok(());
    };
    let dir = test_dir("media-cale")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.project(&dir)?;
    let media_id = agent.import(&media)?;
    let ask = json!({ "op": "frame", "at": "00:00:07.010", "media_id": media_id });
    let image = agent.preview(&ask)?;
    assert_eq!(image.report["at"], "7/1");
    assert_eq!(image.report["at_display"], "00:00:07.000");
    let contained = machine.media_image(&media, Timecode::new(7, 1)?, FrameSize::Thumbnail)?;
    assert!(
        image.bytes == contained.bytes,
        "l'image reçue n'est pas la trame de 7 s"
    );
    let unaligned = Timecode::new(7_010, 1_000)?;
    let after = machine.media_image(&media, unaligned, FrameSize::Thumbnail)?;
    assert!(
        after.bytes != contained.bytes,
        "témoin : à 7,010 s, FrameSource rend déjà la trame de 7 s"
    );
    agent.end()?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
