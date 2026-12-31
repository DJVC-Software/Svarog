//! Déplacer : `move`, `slip`, `slide`.

use serde_json::json;
use svarog_timeline::Timecode;

use super::{TestResult, clips, cut, edit, editing, first_clip, first_media, first_track};

#[test]
fn move_puts_a_clip_where_it_is_asked() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "move",
            "clip_id": clip.to_string(),
            "track_id": track.to_string(),
            "at": "10/1",
        }),
    )?;
    // Le clip de 2 s posé en 10 s : la timeline finit en 12 s.
    assert_eq!(response["duration"], json!("12/1"), "{response}");
    assert_eq!(response["duration_display"], json!("00:00:12.000"));
    Ok(())
}

#[test]
fn slip_moves_the_played_part_and_leaves_the_clip_where_it_is() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?;
    let before = clips(&editor)[0];
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "slip", "clip_id": clip.to_string(), "delta": "1/1" }),
    )?;
    let after = clips(&editor)[0];
    assert_eq!(after.0, before.0, "le clip a bougé");
    assert_eq!(
        after.1.start(),
        before.1.start().checked_add(Timecode::new(1, 1)?)?
    );
    assert_eq!(after.1.duration(), before.1.duration());
    assert_eq!(response["duration"], json!("5/1"), "{response}");
    Ok(())
}

#[test]
fn slide_moves_a_clip_and_trims_its_neighbours() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let track = serde_json::to_value(first_track(&editor)?)?;
    // `slide` exige un voisin de chaque côté : la fixture n'en a que deux
    // clips, un troisième est posé au bout. Sa source commence en 2 s pour
    // qu'il puisse s'allonger par son entrée.
    edit(
        &mut editor,
        &catalog,
        json!({
            "op": "overwrite",
            "track_id": track.to_string(),
            "at": "5/1",
            "source": { "media_id": media, "start": "2/1", "duration": "1/1" },
        }),
    )?;
    let middle = editor
        .timeline()
        .tracks()
        .first()
        .ok_or("timeline sans piste")?
        .clips()
        .values()
        .nth(1)
        .ok_or("piste à un seul clip")?
        .id;
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "slide",
            "clip_id": serde_json::to_value(middle)?.to_string(),
            "delta": "-1/1",
        }),
    )?;
    let after = clips(&editor);
    // Le clip du milieu recule d'une seconde : le premier rend cette
    // seconde, le dernier la prend, et la timeline garde sa durée.
    assert_eq!(after[0].1.duration(), Timecode::new(1, 1)?, "{response}");
    assert_eq!(after[1].0, Timecode::new(1, 1)?, "{response}");
    assert_eq!(after[2].0, Timecode::new(4, 1)?, "{response}");
    assert_eq!(response["duration"], json!("6/1"), "{response}");
    Ok(())
}
