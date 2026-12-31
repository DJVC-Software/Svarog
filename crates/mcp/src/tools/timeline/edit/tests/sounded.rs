//! Le son réglé à la pose (SV-441) : `volume`, `fade_in` et `fade_out`
//! d'`insert` et `overwrite`, sous la règle de `set_clip`.

use serde_json::{Value, json};
use svarog_timeline::EditKind;

use super::{TestResult, cut, edit, editing, first_media, page, refusal};

/// Le clip que la page montre à `position`.
fn clip_at<'a>(page: &'a Value, position: &str) -> Option<&'a Value> {
    page["clips"]
        .as_array()?
        .iter()
        .find(|clip| clip["position"] == json!(position))
}

#[test]
fn an_overwrite_sets_the_volume_and_fades_of_the_clip_it_lays_in_one_step() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let source = json!({ "media_id": media, "start": "0", "duration": "2" });
    let arguments = json!({
        "op": "overwrite", "track": "V1", "at": "10", "source": source,
        "volume": 40, "fade_in": "0.2", "fade_out": "1.2",
    });
    let before = page(&editor)?;
    edit(&mut editor, &catalog, arguments)?;
    let after = page(&editor)?;
    let clip = clip_at(&after, "10/1").ok_or("clip absent")?;
    let sound = json!([clip["volume"], clip["fade_in"], clip["fade_out"]]);
    assert_eq!(sound, json!([40, "1/5", "6/5"]), "{after}");
    assert_eq!(editor.undo()?, EditKind::Overwrite);
    assert_eq!(page(&editor)?["clips"], before["clips"]);
    Ok(())
}

#[test]
fn fades_longer_than_the_clip_they_are_laid_with_are_refused_by_the_domain() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let source = json!({ "media_id": media, "start": "0", "duration": "1" });
    let arguments = json!({
        "op": "insert", "track": "V1", "at": "2", "source": source,
        "fade_in": "0.6", "fade_out": "0.6",
    });
    let before = page(&editor)?;
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "fades_too_long", "{refused:?}");
    assert_eq!(page(&editor)?, before);
    Ok(())
}

#[test]
fn a_volume_out_of_bounds_at_placement_is_refused_with_its_parameter() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let media = first_media(&editor)?;
    let source = json!({ "media_id": media, "duration": "1" });
    let arguments = json!({
        "op": "overwrite", "track": "V1", "at": "10", "source": source, "volume": 401,
    });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "invalid_volume", "{refused:?}");
    assert_eq!(refused.details, Some(json!({ "parameter": "volume" })));
    Ok(())
}
