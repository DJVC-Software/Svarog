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

/// LE CRITÈRE : des vignettes se lisent avec leur clip, leur outil, leur
/// touche de 1 à 9 et leur marque (SV-536) ; une vignette n'est jamais
/// l'action principale.
#[test]
fn frames_are_read_with_their_clip_key_and_mark() -> Result<(), String> {
    let blocks = read(panel(&json!([{ "type": "frames", "frames": [
        { "clip_id": "12", "label": "Angle 1", "tool": "cut",
          "arguments": { "angle": 1 }, "key": "1", "chosen": true },
        { "clip_id": "13", "label": "Angle 2", "tool": "cut" },
    ]}])))?;
    let [Block::Frames(frames)] = blocks.as_slice() else {
        return Err("pas de vignettes".into());
    };
    assert_eq!(frames[0].clip_id, "12");
    assert_eq!(frames[0].key, Some(1));
    assert!(frames[0].chosen && !frames[0].action.primary);
    assert_eq!(frames[0].action.arguments["angle"], 1);
    assert_eq!((frames[1].key, frames[1].chosen), (None, false));
    Ok(())
}

/// LE CRITÈRE : une touche qui n'est pas un seul chiffre de 1 à 9, deux
/// vignettes d'une même touche, plus de neuf vignettes, une image ou une
/// adresse, ou deux rangées de vignettes refusent la réponse entière.
///
/// Les mutations qu'il tue : « 0 » ou « 10 » admis, qui ne seraient la
/// touche d'aucune vignette ; deux vignettes qui se disputent un chiffre ;
/// une image de l'extension laissée passer.
#[test]
fn frames_beyond_their_bounds_refuse_the_whole_answer() {
    let frame = |key: &str| json!({ "clip_id": "1", "label": "A", "tool": "t", "key": key });
    let ten: Vec<Value> = (1..=10)
        .map(|_| json!({ "clip_id": "1", "label": "A", "tool": "t" }))
        .collect();
    let row = |frames: Value| json!({ "type": "frames", "frames": frames });
    let cases = [
        json!([row(json!([frame("0")]))]),
        json!([row(json!([frame("10")]))]),
        json!([row(json!([frame("a")]))]),
        json!([row(json!([frame("2"), frame("2")]))]),
        json!([row(Value::Array(ten))]),
        json!([row(json!([]))]),
        json!([row(
            json!([{ "clip_id": "1", "label": "A", "tool": "t", "png": "AAAA" }])
        )]),
        json!([row(json!([{ "clip_id": "", "label": "A", "tool": "t" }]))]),
        json!([row(json!([frame("1")])), row(json!([frame("2")]))]),
    ];
    for case in cases {
        assert!(read(panel(&case)).is_err(), "{case}");
    }
}
