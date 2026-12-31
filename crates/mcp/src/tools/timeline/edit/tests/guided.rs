//! La piste guide par `set_track` (SV-485) : écrite, relue par la page
//! avec le passage à recopier, refusée hors d'une piste audio.

use serde_json::{Value, json};
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_media, first_track, page, refusal};

/// La piste `name` de la page.
fn track(page: &Value, name: &str) -> Value {
    let tracks = page["tracks"].as_array().cloned().unwrap_or_default();
    let found = tracks.into_iter().find(|track| track["name"] == name);
    found.unwrap_or(Value::Null)
}

/// Tue : le champ ignoré, le passage tu ou faux, ou défait sous un
/// autre nom.
#[test]
fn a_guide_says_which_passage_to_pick_in_the_app() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    for op in [
        json!({ "op": "add_track", "kind": "audio", "name": "Son tendance" }),
        json!({ "op": "overwrite", "track": "Son tendance", "at": "0",
                "source": { "media_id": media, "start": "12.4", "duration": "2" } }),
    ] {
        edit(&mut editor, &catalog, op)?;
    }
    let before = track(&page(&editor)?, "Son tendance");
    assert_eq!(before["guide"], json!(false));
    assert!(before.get("guide_passage").is_none(), "{before}");
    let marked = json!({ "op": "set_track", "track": "Son tendance", "guide": true });
    edit(&mut editor, &catalog, marked)?;
    let guide = track(&page(&editor)?, "Son tendance");
    assert_eq!(guide["guide"], json!(true));
    assert_eq!(guide["guide_passage"]["at"], json!("62/5"), "{guide}");
    assert_eq!(guide["guide_passage"]["shown"], json!("0:12.4"));
    assert_eq!(
        guide["guide_passage"]["says"],
        json!("dans TikTok, choisis le passage qui commence à 0:12.4")
    );
    assert_eq!(editor.undo()?, EditKind::SetGuide);
    Ok(())
}

#[test]
fn a_guide_is_refused_on_a_video_track() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let video = serde_json::to_value(first_track(&editor)?)?.to_string();
    let asked = json!({ "op": "set_track", "track_id": video, "guide": true });
    let refused = refusal(&mut editor, &catalog, asked)?;
    assert_eq!(refused.code, "wrong_track_kind");
    Ok(())
}
