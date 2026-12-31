//! Régler : `set_track`, `set_clip` (SV-272) — ce que la frontière refuse
//! d'un réglage, et ce qu'elle laisse au domaine.
//!
//! Chaque refus est relu sur la page que `timeline_inspect` rendrait : un
//! refus qui aurait écrit la moitié d'un appel tomberait sur la page, non
//! sur le code.

use std::error::Error as StdError;

use serde::Serialize;
use serde_json::{Value, json};
use svarog_timeline::Editor;

use crate::error::ToolError;

use super::{TestResult, cut, edit, editing, first_clip, first_track, page, refusal};

/// La forme décimale de `id`, telle que l'agent l'écrit.
fn decimal(id: impl Serialize) -> Result<String, Box<dyn StdError>> {
    Ok(serde_json::to_value(id)?.to_string())
}

/// Les cinq réglages de la page : nom, silence et verrou de la première
/// piste, activation et vitesse de son premier clip.
fn settings(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    let page = page(editor)?;
    Ok(json!([
        page["tracks"][0]["name"],
        page["tracks"][0]["muted"],
        page["tracks"][0]["locked"],
        page["clips"][0]["enabled"],
        page["clips"][0]["speed"],
    ]))
}

/// Un refus qui ne vient pas du domaine : son code, et le paramètre que ses
/// détails nomment.
fn named(refused: &ToolError) -> (String, Value) {
    let parameter = refused
        .details
        .as_ref()
        .map_or(Value::Null, |details| details["parameter"].clone());
    (refused.code.to_owned(), parameter)
}

/// Sans champ à changer, chacune des deux formes est refusée comme
/// l'`update` vide de `text_layer_edit`, et rien n'est écrit.
///
/// Tue : le refus retiré (l'appel aboutirait sans rien écrire), ou rendu
/// sous un autre code.
#[test]
fn a_setting_without_a_field_is_refused_as_an_empty_update() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = decimal(first_track(&editor)?)?;
    let clip = decimal(first_clip(&editor)?)?;
    let before = page(&editor)?;
    for arguments in [
        json!({ "op": "set_track", "track_id": track }),
        json!({ "op": "set_clip", "clip_id": clip }),
    ] {
        let refused = refusal(&mut editor, &catalog, arguments.clone())?;
        assert_eq!(refused.code, "empty_update", "{arguments}");
    }
    assert_eq!(page(&editor)?, before);
    Ok(())
}

/// Deux champs dans un `set_clip` : refusés avant le domaine, le second
/// nommé, et le premier n'est pas écrit non plus.
///
/// Tue : le second champ ignoré (le premier serait écrit), les deux écrits
/// en deux pas, le premier nommé au lieu du second.
#[test]
fn a_clip_setting_with_two_fields_is_refused_naming_the_second_and_writes_neither() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = decimal(first_clip(&editor)?)?;
    let before = page(&editor)?;
    let arguments = json!({ "op": "set_clip", "clip_id": clip, "enabled": false, "speed": "2/1" });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    let expected = ("exclusive_params".to_owned(), json!("speed"));
    assert_eq!(named(&refused), expected);
    assert_eq!(page(&editor)?, before);
    Ok(())
}

/// Plusieurs champs dans un `set_track` (SV-474) : tous écrits, en un
/// seul pas d'historique.
///
/// Tue : un champ ignoré ; un pas par champ, qu'un retour ne défairait
/// qu'à moitié.
#[test]
fn a_track_setting_with_several_fields_writes_them_all_in_one_step() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = decimal(first_track(&editor)?)?;
    let before = edit(
        &mut editor,
        &catalog,
        json!({ "op": "set_track", "track_id": track, "name": "V1" }),
    )?;
    let arguments = json!({ "op": "set_track", "track_id": track, "name": "Caméra", "muted": true, "locked": true });
    let answer = edit(&mut editor, &catalog, arguments)?;
    assert_eq!(
        settings(&editor)?,
        json!(["Caméra", true, true, true, "1/1"])
    );
    let position = |answer: &Value| answer["history_position"].as_u64().unwrap_or(0);
    assert_eq!(position(&answer), position(&before) + 1, "{answer}");
    Ok(())
}

/// Un refus du domaine sur l'un des champs n'écrit aucun des autres : le
/// ducking sous une piste qui n'existe pas laisse le nom en place.
///
/// Tue : les champs écrits l'un après l'autre sans lot, le premier gardé.
#[test]
fn a_track_setting_refused_on_one_field_writes_none() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = decimal(first_track(&editor)?)?;
    let before = page(&editor)?;
    let arguments = json!({ "op": "set_track", "track_id": track, "name": "Caméra",
        "duck": { "under_track": "Nulle part", "depth": 9 } });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "unknown_track_name", "{refused:?}");
    assert_eq!(page(&editor)?, before);
    Ok(())
}

/// Une vitesse que la grammaire du domaine ne lit pas est refusée à la
/// frontière, en `invalid_speed`, le paramètre nommé.
///
/// Tue : la vitesse lue par une autre grammaire que celle du `Ratio`, ou
/// refusée sous `invalid_time`.
#[test]
fn a_speed_that_is_not_a_fraction_is_refused_before_the_domain() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = decimal(first_clip(&editor)?)?;
    for written in ["2.5", "-1/2", "1/0", "00:00:01.000"] {
        let arguments = json!({ "op": "set_clip", "clip_id": clip, "speed": written });
        let refused = refusal(&mut editor, &catalog, arguments)?;
        let expected = ("invalid_speed".to_owned(), json!("speed"));
        assert_eq!(named(&refused), expected, "{written}");
    }
    Ok(())
}

/// Zéro est bien écrit : il passe la frontière, et c'est le domaine qui le
/// refuse, en `zero_speed`, sans rien écrire (SV-270).
///
/// Tue : le zéro refusé à la frontière, sous `invalid_speed` ; le zéro
/// rabattu sur une autre vitesse.
#[test]
fn a_zero_speed_passes_the_boundary_and_the_domain_refuses_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = decimal(first_clip(&editor)?)?;
    let before = page(&editor)?;
    let arguments = json!({ "op": "set_clip", "clip_id": clip, "speed": "0/1" });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "zero_speed");
    assert_eq!(page(&editor)?, before);
    Ok(())
}

/// Chaque champ écrit ce qu'il nomme, et rien d'autre : relu par la page,
/// chaque réglage d'une piste et d'un clip un à un.
///
/// Chaque champ est écrit deux fois, les autres réglages de son entité à
/// deux valeurs différentes : une fois à leur valeur de départ, une fois
/// ailleurs. Écrit une seule fois, un champ qui récrirait aussi un réglage
/// absent à la valeur qu'il porte déjà ne changerait rien sur la page —
/// `name` qui remettrait `muted` à `false` sur une piste qui ne l'est pas
/// encore, `enabled` qui remettrait la vitesse à `1/1` avant tout
/// changement de vitesse. Le verrou est levé avant les clips, qu'il
/// retiendrait.
///
/// Tue : un champ qui écrirait le réglage d'un autre (`muted` écrit dans
/// `locked`, `enabled` joué en vitesse) ; un champ qui écrirait aussi un
/// réglage absent, à quelque valeur que ce soit (`name` qui remet `muted`
/// à `false`, `enabled` qui remet la vitesse à `1/1`).
#[test]
fn each_field_writes_the_setting_it_names_and_no_other() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = decimal(first_track(&editor)?)?;
    let clip = decimal(first_clip(&editor)?)?;
    assert_eq!(settings(&editor)?, json!(["V1", false, false, true, "1/1"]));
    let steps = [
        json!({ "op": "set_track", "track_id": track, "name": "Caméra" }),
        json!({ "op": "set_track", "track_id": track, "muted": true }),
        json!({ "op": "set_track", "track_id": track, "locked": true }),
        json!({ "op": "set_track", "track_id": track, "name": "Plan" }),
        json!({ "op": "set_track", "track_id": track, "muted": false }),
        json!({ "op": "set_track", "track_id": track, "locked": false }),
        json!({ "op": "set_clip", "clip_id": clip, "enabled": false }),
        json!({ "op": "set_clip", "clip_id": clip, "speed": "2/1" }),
        json!({ "op": "set_clip", "clip_id": clip, "enabled": true }),
        json!({ "op": "set_clip", "clip_id": clip, "speed": "1/1" }),
    ];
    let expected = [
        json!(["Caméra", false, false, true, "1/1"]),
        json!(["Caméra", true, false, true, "1/1"]),
        json!(["Caméra", true, true, true, "1/1"]),
        json!(["Plan", true, true, true, "1/1"]),
        json!(["Plan", false, true, true, "1/1"]),
        json!(["Plan", false, false, true, "1/1"]),
        json!(["Plan", false, false, false, "1/1"]),
        json!(["Plan", false, false, false, "2/1"]),
        json!(["Plan", false, false, true, "2/1"]),
        json!(["Plan", false, false, true, "1/1"]),
    ];
    for (arguments, after) in steps.into_iter().zip(expected) {
        edit(&mut editor, &catalog, arguments.clone())?;
        assert_eq!(settings(&editor)?, after, "{arguments}");
    }
    Ok(())
}
