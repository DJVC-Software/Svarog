//! Le son d'un clip par `set_clip` (SV-391) : `volume`, `fade_in`,
//! `fade_out`, relus par la page, défaits et refaits, et ce que la
//! frontière et le domaine en refusent.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::{EditKind, Editor};

use super::{TestResult, cut, edit, editing, first_clip, page, refusal};

/// Le volume et les deux fondus du premier clip, tels que la page les rend.
fn sound(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    let page = page(editor)?;
    let clip = &page["clips"][0];
    Ok(json!([clip["volume"], clip["fade_in"], clip["fade_out"]]))
}

/// Chaque champ écrit le réglage qu'il nomme, la page le relit, et
/// défaire puis refaire rend chaque état sous le nom `set_clip`.
///
/// Tue : un fondu écrit dans l'autre, le volume ignoré, un pas
/// d'historique manquant ou nommé d'un autre mot.
#[test]
fn volume_and_fades_are_written_read_back_undone_and_redone() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    assert_eq!(sound(&editor)?, json!([100, "0/1", "0/1"]));
    for arguments in [
        json!({ "op": "set_clip", "clip_id": clip, "volume": 35 }),
        json!({ "op": "set_clip", "clip_id": clip, "fade_in": "1/4" }),
        json!({ "op": "set_clip", "clip_id": clip, "fade_out": "00:00:00.500" }),
    ] {
        edit(&mut editor, &catalog, arguments)?;
    }
    let after = json!([35, "1/4", "1/2"]);
    assert_eq!(sound(&editor)?, after);
    for _ in 0..3 {
        assert_eq!(editor.undo()?, EditKind::SetSound);
    }
    assert_eq!(sound(&editor)?, json!([100, "0/1", "0/1"]));
    for _ in 0..3 {
        editor.redo()?;
    }
    assert_eq!(sound(&editor)?, after);
    Ok(())
}

/// Un volume hors bornes et un fondu mal écrit sont refusés à la
/// frontière ; deux champs du son ensemble aussi, comme tout `set_clip`.
///
/// Tue : le volume pris tel quel au-delà de 400, un fondu lu par une autre
/// grammaire, ou le son laissé hors de la règle d'un seul champ.
#[test]
fn the_boundary_refuses_a_bad_volume_a_bad_fade_and_two_fields() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let cases = [
        (json!({ "volume": 401 }), "invalid_volume"),
        (json!({ "fade_in": "demi" }), "invalid_time"),
        (
            json!({ "volume": 50, "fade_out": "1/2" }),
            "exclusive_params",
        ),
    ];
    for (fields, code) in cases {
        let mut arguments = json!({ "op": "set_clip", "clip_id": clip });
        for (name, value) in fields.as_object().into_iter().flatten() {
            arguments[name] = value.clone();
        }
        let refused = refusal(&mut editor, &catalog, arguments.clone())?;
        assert_eq!(refused.code, code, "{arguments}");
    }
    Ok(())
}

/// Des fondus plus longs que le clip passent la frontière et le domaine
/// les refuse, en `fades_too_long`, sans rien écrire.
///
/// Tue : la règle de la somme oubliée, ou jugée à la frontière sous un
/// autre code.
#[test]
fn fades_longer_than_the_clip_are_refused_by_the_domain() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let before = page(&editor)?;
    let arguments = json!({ "op": "set_clip", "clip_id": clip, "fade_in": "3600/1" });
    let refused = refusal(&mut editor, &catalog, arguments)?;
    assert_eq!(refused.code, "fades_too_long");
    assert_eq!(page(&editor)?, before);
    Ok(())
}
