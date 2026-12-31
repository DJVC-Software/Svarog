//! Marquer : `set_marker`, `remove_marker` (SV-272), relus sur la page que
//! `timeline_inspect` rendrait.

use serde_json::{Value, json};

use super::{TestResult, cut, edit, editing, page};

/// Les identifiants que la réponse dit avoir créés sous `field`.
fn created(response: &Value, field: &str) -> Vec<Value> {
    response[field].as_array().cloned().unwrap_or_default()
}

/// Un marqueur posé rend son identifiant, et rien d'autre de créé ; la
/// page le relit à son instant, avec son titre, sa couleur et sa note, et
/// `remove_marker` le retire sous cet identifiant.
///
/// Tue : l'identifiant non rendu, ou rendu sous la liste des clips ; un
/// champ du marqueur perdu ou pris d'un autre ; un retrait sans effet.
#[test]
fn set_marker_returns_the_marker_it_posed_and_remove_marker_takes_it_back() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let posed = json!({
        "op": "set_marker", "at": "00:00:01.500", "label": "Reprise",
        "color": "green", "note": "voix à refaire",
    });
    let response = edit(&mut editor, &catalog, posed)?;
    let ids = created(&response, "created_marker_ids");
    assert_eq!(ids.len(), 1, "{response}");
    assert_eq!(created(&response, "created_clip_ids"), Vec::<Value>::new());
    assert_eq!(created(&response, "created_track_ids"), Vec::<Value>::new());
    let markers = page(&editor)?["markers"].clone();
    let expected = json!([{
        "id": ids[0], "at": "3/2", "at_display": "00:00:01.500",
        "label": "Reprise", "color": "green", "note": "voix à refaire",
    }]);
    assert_eq!(markers, expected);
    let removed = edit(
        &mut editor,
        &catalog,
        json!({ "op": "remove_marker", "marker_id": ids[0] }),
    )?;
    assert_eq!(removed["history_position"], json!(2), "{removed}");
    assert_eq!(page(&editor)?["markers"], json!([]));
    Ok(())
}

/// Chaque couleur que la forme accepte se relit sous le même mot : la
/// table d'entrée et celle de `timeline_inspect` sont deux écritures, et
/// c'est cette épreuve qui les tient ensemble.
///
/// Tue : deux couleurs échangées dans l'une des deux tables.
#[test]
fn every_marker_colour_posed_reads_back_under_the_same_word() -> TestResult {
    const COLOURS: [&str; 8] = [
        "red", "orange", "yellow", "green", "cyan", "blue", "purple", "white",
    ];
    let (mut editor, catalog) = editing(cut()?)?;
    for (second, colour) in (1_i64..).zip(COLOURS) {
        let posed = json!({
            "op": "set_marker", "at": format!("{second}/1"), "label": colour, "color": colour,
        });
        edit(&mut editor, &catalog, posed)?;
    }
    let read: Vec<(Value, Value)> = page(&editor)?["markers"]
        .as_array()
        .ok_or("marqueurs absents")?
        .iter()
        .map(|marker| (marker["label"].clone(), marker["color"].clone()))
        .collect();
    let expected: Vec<(Value, Value)> = COLOURS
        .into_iter()
        .map(|colour| (json!(colour), json!(colour)))
        .collect();
    assert_eq!(read, expected);
    Ok(())
}

/// Un identifiant qu'aucun marqueur ne porte : la réponse aboutit, rien
/// n'est écrit, et le rang ne bouge pas — le domaine n'a pas de refus à
/// rendre, et l'outil n'en invente pas.
///
/// Tue : un retrait qui poserait un pas d'historique sans rien retirer.
#[test]
fn removing_a_marker_no_marker_carries_writes_nothing() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let before = page(&editor)?;
    let response = edit(
        &mut editor,
        &catalog,
        json!({ "op": "remove_marker", "marker_id": "999" }),
    )?;
    assert_eq!(response["history_position"], json!(0), "{response}");
    assert_eq!(page(&editor)?, before);
    Ok(())
}
