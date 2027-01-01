//! Un bloc imbriqué (SV-525) s'écrit en `Stack.1` dans sa piste, ses
//! pistes en `Track.1`, la part montrée en `source_range`, en trames.

use serde_json::json;
use svarog_timeline::{FrameRate, IdGen, MediaId, Timecode, TrackKind};

use super::{clip, exported, project, timeline};

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Tue : un bloc écrit en clip d'un fichier de cache, ses pistes perdues,
/// la part montrée écrite en temps de la piste plutôt que du contenu, son
/// nom perdu.
#[test]
fn a_block_is_written_as_a_nested_stack_of_its_tracks() -> TestResult {
    let mut timeline = timeline()?;
    let low = timeline.add_track(TrackKind::Video, "V1")?;
    let high = timeline.add_track(TrackKind::Video, "V2")?;
    let first = clip(&mut timeline, 1, 2)?;
    let second = clip(&mut timeline, 2, 2)?;
    let clips = [first.id, second.id];
    timeline.add_clip(low, first)?;
    timeline.add_clip(high, second)?;
    let plan = timeline.nest_plan(&clips)?;
    let mut project = project(timeline);
    let mut ids = IdGen::new();
    let _: MediaId = ids.fresh()?;
    let media = project
        .media
        .pose_nest(&mut ids, plan.nest().clone(), FrameRate::FPS_25)?;
    let cited = project.media.media_ref(media).ok_or("bloc absent")?;
    project.timeline.nest(&plan, &cited)?;
    project.timeline.split(low, Timecode::new(2, 1)?)?;
    let otio = exported(&project)?;
    let track = &otio["tracks"]["children"][0]["children"];
    let right = &track[2];
    assert_eq!(track[0]["OTIO_SCHEMA"], json!("Gap.1"), "{otio}");
    assert_eq!(track[1]["OTIO_SCHEMA"], json!("Stack.1"), "{otio}");
    assert_eq!(right["OTIO_SCHEMA"], json!("Stack.1"), "{otio}");
    assert_eq!(right["name"], json!("Bloc 1"));
    assert_eq!(right["source_range"]["start_time"]["value"], json!(25));
    assert_eq!(right["source_range"]["duration"]["value"], json!(50));
    let inner: Vec<_> = right["children"]
        .as_array()
        .map(|tracks| tracks.iter().map(|track| track["name"].clone()).collect())
        .unwrap_or_default();
    assert_eq!(inner, [json!("V1"), json!("V2")]);
    assert_eq!(
        right["children"][1]["children"][0]["OTIO_SCHEMA"],
        json!("Gap.1"),
        "le second clip commence une seconde après le premier"
    );
    assert_eq!(right["metadata"]["svarog"]["nested_media"], json!(media));
    Ok(())
}
