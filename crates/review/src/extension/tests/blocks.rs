//! Les blocs d'un panneau, lus à la frontière (SV-498).

use serde_json::{Value, json};

use crate::extension::blocks::read;
use crate::extension::{Block, Shape, Tone};

fn panel(blocks: &Value) -> Value {
    json!({ "blocks": blocks })
}

/// LE CRITÈRE : les quatre sortes de blocs se lisent, chacune avec ce que
/// la fenêtre en dessine.
#[test]
fn text_table_chart_and_buttons_are_read() -> Result<(), String> {
    let blocks = read(panel(&json!([
        { "type": "text", "text": "Trois plans", "style": "title" },
        { "type": "text", "text": "courant" },
        { "type": "table", "columns": ["Plan", "Durée"], "rows": [["1", "2,0 s"]] },
        { "type": "chart", "shape": "bars", "unit": "s",
          "points": [{ "label": "Plan 1", "value": 2.0 }] },
        { "type": "buttons", "buttons": [
            { "label": "Marquer", "tool": "mark", "arguments": { "seconds": 4 }, "primary": true },
        ]},
    ])))?;
    assert_eq!(blocks.len(), 5);
    assert!(matches!(
        &blocks[0],
        Block::Text {
            tone: Tone::Title,
            ..
        }
    ));
    assert!(matches!(
        &blocks[1],
        Block::Text {
            tone: Tone::Body,
            ..
        }
    ));
    assert!(matches!(&blocks[2], Block::Table { rows, .. } if rows.len() == 1));
    let Block::Chart(chart) = &blocks[3] else {
        return Err("pas de graphique".into());
    };
    assert_eq!((chart.shape, chart.unit.as_str()), (Shape::Bars, "s"));
    let Block::Buttons(actions) = &blocks[4] else {
        return Err("pas de boutons".into());
    };
    assert_eq!(actions[0].tool, "mark");
    assert_eq!(actions[0].arguments["seconds"], 4);
    assert!(actions[0].primary);
    Ok(())
}

/// LE CRITÈRE : rien d'autre que les blocs déclarés n'entre dans la
/// fenêtre ; la réponse entière est refusée, et la raison nomme le bloc.
///
/// Les mutations qu'il tue : un type inconnu (une image, du code) laissé
/// passer ; un champ en trop ignoré ; une ligne de tableau bancale qui
/// décalerait les colonnes ; un graphique sans point ; une borne oubliée.
#[test]
fn anything_but_declared_blocks_refuses_the_whole_answer() {
    let many: Vec<Value> = (0..65)
        .map(|_| json!({ "type": "text", "text": "x" }))
        .collect();
    let cases = [
        json!([{ "type": "html", "text": "<b>x</b>" }]),
        json!([{ "type": "text", "text": "x", "color": "#ff0000" }]),
        json!([{ "type": "table", "columns": ["a", "b"], "rows": [["1"]] }]),
        json!([{ "type": "chart", "shape": "bars", "points": [] }]),
        json!([{ "type": "chart", "shape": "pie", "points": [{ "label": "a", "value": 1 }] }]),
        json!([{ "type": "buttons", "buttons": [{ "label": " ", "tool": "t" }] }]),
        json!([{ "type": "text", "text": "x".repeat(2_001) }]),
        Value::Array(many),
    ];
    for case in cases {
        let refused = read(panel(&case));
        assert!(refused.is_err(), "{case}");
    }
    let named = read(panel(
        &json!([{ "type": "text", "text": "x" }, { "type": "html" }]),
    ));
    assert!(named.is_err_and(|why| why.contains("illisibles") || why.contains("bloc 2")));
}

/// Une réponse qui n'a pas la forme `{"blocks": [...]}` est refusée.
#[test]
fn an_answer_without_blocks_is_refused() {
    assert!(read(json!({ "texte": "bonjour" })).is_err());
    assert!(read(json!([])).is_err());
}
