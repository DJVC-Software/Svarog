//! Les effets du son par `set_clip` et le ducking par `set_track`
//! (SV-414) : écrits, relus par la page, défaits sous leur nom, et
//! refusés hors bornes.

use serde_json::{Value, json};
use svarog_timeline::{Alert, Defect, EditKind, MixThresholds, check_mix, fixtures};

use super::{TestResult, cut, edit, editing, first_clip, first_media, first_track, page, refusal};

/// Tue : un membre absent remis à zéro au lieu d'être gardé, des effets
/// tus par la page, ou défaits sous un autre nom que `set_clip`.
#[test]
fn effects_are_patched_member_by_member_read_back_and_undone() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    assert_eq!(page(&editor)?["clips"][0].get("effects"), None);
    for effects in [
        json!({ "low": 6, "denoise": 40 }),
        json!({ "clear_voice": true }),
    ] {
        let arguments = json!({ "op": "set_clip", "clip_id": clip, "effects": effects });
        edit(&mut editor, &catalog, arguments)?;
    }
    let effects = &page(&editor)?["clips"][0]["effects"];
    assert_eq!(effects["low"], json!(6), "{effects}");
    assert_eq!(effects["denoise"], json!(40), "{effects}");
    assert_eq!(effects["clear_voice"], json!(true), "{effects}");
    assert_eq!(editor.undo()?, EditKind::SetSound);
    assert_eq!(
        page(&editor)?["clips"][0]["effects"]["clear_voice"],
        json!(false)
    );
    Ok(())
}

/// Tue : un effet pris tel quel au-delà de ses bornes, ou un objet vide
/// qui écrirait un pas pour rien.
#[test]
fn an_effect_beyond_its_bounds_or_an_empty_object_is_refused() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    for (effects, code) in [
        (json!({ "high": 13 }), "invalid_params"),
        (json!({ "compress": 101 }), "invalid_params"),
        (json!({}), "empty_update"),
    ] {
        let arguments = json!({ "op": "set_clip", "clip_id": clip, "effects": effects });
        let refused = refusal(&mut editor, &catalog, arguments)?;
        assert_eq!(refused.code, code, "{effects}");
    }
    Ok(())
}

/// Tue : un ducking ignoré, gardé après `depth: 0`, posé sous la piste
/// elle-même, ou défait sous un autre nom que `set_track`.
#[test]
fn a_duck_is_written_removed_and_refused_under_its_own_track() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let tracks = editor.timeline().tracks();
    let voice = tracks
        .get(1)
        .map(svarog_timeline::Track::id)
        .ok_or("une seule piste")?;
    let voice = serde_json::to_value(voice)?.to_string();
    let duck = json!({ "under": voice, "depth": 9 });
    edit(
        &mut editor,
        &catalog,
        json!({ "op": "set_track", "track_id": track, "duck": duck }),
    )?;
    let read = &page(&editor)?["tracks"][0]["duck"];
    assert_eq!(read["depth"], json!(9), "{read}");
    assert_eq!(read["under"], json!(voice), "{read}");
    let removed = json!({ "op": "set_track", "track_id": track, "duck": { "depth": 0 } });
    edit(&mut editor, &catalog, removed)?;
    assert_eq!(page(&editor)?["tracks"][0]["duck"], json!(null));
    assert_eq!(editor.undo()?, EditKind::SetDuck);
    let itself =
        json!({ "op": "set_track", "track_id": track, "duck": { "under": track, "depth": 6 } });
    let refused = refusal(&mut editor, &catalog, itself)?;
    assert_eq!(refused.code, "self_duck");
    Ok(())
}

/// Une musique posée sous la voix `A1` de la fixture et baissée par
/// `duck` : combien d'alertes `music_not_ducked` le contrôle par défaut
/// lève, et la baisse écrite.
fn not_ducked(duck: &Value) -> Result<(usize, Value), Box<dyn std::error::Error>> {
    let (mut editor, catalog) = editing(fixtures::multitrack()?)?;
    let media = first_media(&editor)?;
    for op in [
        json!({ "op": "add_track", "kind": "audio", "name": "Musique" }),
        json!({ "op": "overwrite", "track": "Musique", "at": "0",
                "source": { "media_id": media, "duration": "5" } }),
        json!({ "op": "set_track", "track": "Musique", "duck": duck }),
    ] {
        edit(&mut editor, &catalog, op)?;
    }
    let alerts = check_mix(editor.timeline(), &MixThresholds::default())?;
    let missed = |alert: &&Alert| matches!(alert.defect, Defect::MusicNotDucked { .. });
    let page = page(&editor)?;
    let tracks = page["tracks"].as_array().ok_or("pistes absentes")?;
    let music = tracks.iter().find(|track| track["name"] == "Musique");
    let depth = music.map_or(Value::Null, |track| track["duck"]["depth"].clone());
    Ok((alerts.iter().filter(missed).count(), depth))
}

/// Un ducking sans `depth` baisse de ce que le contrôle du mix exige par
/// défaut (SV-474) : aucune `music_not_ducked` derrière lui, quand un
/// décibel de moins en lève une.
///
/// Tue : un défaut de `depth` écrit à part de celui du contrôle.
#[test]
fn a_duck_without_depth_satisfies_the_default_mix_check() -> TestResult {
    let (found, depth) = not_ducked(&json!({ "under_track": "A1" }))?;
    assert_eq!(found, 0, "{depth}");
    let less = depth.as_i64().ok_or("profondeur absente")? - 1;
    let (found, _) = not_ducked(&json!({ "under_track": "A1", "depth": less }))?;
    assert_eq!(found, 1);
    Ok(())
}
