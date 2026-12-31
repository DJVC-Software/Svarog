//! Ce que la frontière refuse avant le domaine : une valeur mal écrite,
//! sous le code de sa grammaire et avec le nom du paramètre fautif, et un
//! `update` qui ne nomme rien.

use serde_json::{Value, json};
use svarog_timeline::{Editor, TrackKind};

use super::{TestResult, create_on, editing, layer_saying, refused, track_of, written};

/// Chaque appel de `cases` refusé sous son code, le paramètre fautif en
/// détails, sans rien écrire.
fn refused_naming(editor: &mut Editor, cases: Vec<(Value, &str, &str)>) -> TestResult {
    for (arguments, code, parameter) in cases {
        let named = arguments.to_string();
        let refusal = refused(editor, arguments)?;
        assert_eq!(refusal.code, code, "{named} : {refusal:?}");
        assert_eq!(
            refusal.details,
            Some(json!({ "parameter": parameter })),
            "{named}"
        );
    }
    Ok(())
}

/// Le style d'un `create`, blanc à 48 px, où `field` vaut `value`.
fn with_style(field: &str, value: &str) -> Value {
    let mut style = json!({
        "font_family": "DejaVu Sans",
        "size_px": 48,
        "color": "#ffffffff",
        "align": "center",
    });
    style[field] = json!(value);
    json!({ "style": style })
}

#[test]
fn a_malformed_identifier_or_time_names_the_parameter_at_fault() -> TestResult {
    let mut editor = editing()?;
    let text = written(track_of(&editor, TrackKind::Text)?)?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    let clock_duration = json!({ "start": "0/1", "duration": "2s" });
    refused_naming(
        &mut editor,
        vec![
            (create_on("01", "5/1", &json!({})), "invalid_id", "track_id"),
            (
                json!({ "op": "delete", "layer_id": "douze" }),
                "invalid_id",
                "layer_id",
            ),
            (
                create_on(&text, "2,5", &json!({})),
                "invalid_time",
                "range.start",
            ),
            (
                json!({ "op": "update", "layer_id": title, "range": clock_duration }),
                "invalid_time",
                "range.duration",
            ),
        ],
    )?;
    // Un intervalle vide est bien écrit : c'est le domaine qui le refuse,
    // avant la commande, sous sa règle.
    let mut empty = create_on(&text, "5/1", &json!({}));
    empty["range"]["duration"] = json!("0/1");
    assert_eq!(refused(&mut editor, empty)?.code, "empty_range");
    Ok(())
}

#[test]
fn a_malformed_colour_or_fraction_names_the_parameter_at_fault() -> TestResult {
    let mut editor = editing()?;
    let text = written(track_of(&editor, TrackKind::Text)?)?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    let update = |field: &str, value: Value| {
        let mut arguments = json!({ "op": "update", "layer_id": title });
        arguments[field] = value;
        arguments
    };
    let outline = json!({ "outline": { "color": "noir", "width_px": 2 } });
    refused_naming(
        &mut editor,
        vec![
            (
                create_on(&text, "5/1", &with_style("color", "#fff")),
                "invalid_color",
                "style.color",
            ),
            (
                create_on(&text, "5/1", &with_style("background", "transparent")),
                "invalid_color",
                "style.background",
            ),
            (
                update("style", outline),
                "invalid_color",
                "style.outline.color",
            ),
            (
                update("position", json!({ "x": "0.5", "y": "1/2" })),
                "invalid_position",
                "position.x",
            ),
            (
                update("position", json!({ "x": "1/2", "y": "-1/2" })),
                "invalid_position",
                "position.y",
            ),
        ],
    )
}

/// Un `update` qui ne nomme rien — ou seulement ce qui vaut l'absence —
/// est refusé plutôt que rendu en succès vide.
#[test]
fn an_update_naming_nothing_to_change_is_refused() -> TestResult {
    let mut editor = editing()?;
    let title = written(layer_saying(&editor, "Titre")?.id)?;
    for more in [
        json!({}),
        json!({ "style": {} }),
        json!({ "style": { "outline": null, "background": null } }),
        json!({ "content": null, "range": null, "position": null, "anchor": null }),
    ] {
        let mut arguments = json!({ "op": "update", "layer_id": title });
        if let (Some(fields), Some(more)) = (arguments.as_object_mut(), more.as_object()) {
            fields.extend(more.clone());
        }
        let named = arguments.to_string();
        let refusal = refused(&mut editor, arguments)?;
        assert_eq!(refusal.code, "empty_update", "{named} : {refusal:?}");
        assert_eq!(refusal.details, None, "{named}");
    }
    Ok(())
}
