//! Les limites du rendu d'un style écrit par un fournisseur (SV-473).

use serde_json::json;

use super::{parse, schema, shape};

fn neon() -> serde_json::Value {
    json!({
        "name": "Néon", "font_family": "DejaVu Sans", "size_px": 96, "color": "#ffffffff",
        "bold": true, "outline": { "color": "#00e5ffff", "width_px": 6 }, "shadow": null,
        "background": null, "entrance": { "kind": "slide_up", "duration_ms": 400 },
        "exit": null
    })
}

#[test]
fn a_style_written_in_shape_reads_back_the_same() -> Result<(), String> {
    let styling = parse(&neon().to_string())?;
    assert_eq!(parse(&shape(&styling).to_string())?, styling);
    Ok(())
}

#[test]
fn a_background_with_an_outline_is_refused_as_the_render_rule_says() {
    let mut style = neon();
    style["background"] = json!({ "color": "#000000b3", "padding_px": 20, "radius_px": 8 });
    let refused = parse(&style.to_string());
    assert_eq!(
        refused,
        Err("hors des limites du rendu : un fond exclut contour et ombre".into())
    );
}

#[test]
fn an_unknown_field_or_a_gesture_too_long_is_refused() {
    let mut extra = neon();
    extra["glow"] = json!(true);
    assert!(parse(&extra.to_string()).is_err_and(|why| why.contains("glow")));
    let mut slow = neon();
    slow["entrance"]["duration_ms"] = json!(5000);
    let refused = parse(&slow.to_string());
    assert_eq!(
        refused,
        Err("hors des limites du rendu : durée d'un geste 5000 (100 à 2000)".into())
    );
}

#[test]
fn a_font_that_a_render_filter_would_read_as_syntax_is_refused() {
    let mut style = neon();
    style["font_family"] = json!("Sans:fontfile=/etc/passwd");
    assert!(parse(&style.to_string()).is_err_and(|why| why.starts_with("police refusé")));
}

/// La sortie stricte des services veut chaque objet fermé et chaque
/// champ requis.
#[test]
fn every_object_of_the_schema_is_closed_and_requires_all_its_fields() {
    let schema = schema();
    let mut objects = vec![&schema];
    let mut seen = 0;
    while let Some(object) = objects.pop() {
        if object["type"] == "object" {
            seen += 1;
            assert_eq!(object["additionalProperties"], false);
            let fields = object["properties"]
                .as_object()
                .map_or(0, serde_json::Map::len);
            assert_eq!(object["required"].as_array().map(Vec::len), Some(fields));
        }
        let nested = object["properties"]
            .as_object()
            .into_iter()
            .flat_map(|map| map.values());
        let options = object["anyOf"].as_array().into_iter().flatten();
        objects.extend(nested.chain(options));
    }
    assert_eq!(seen, 6);
}
