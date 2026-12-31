//! L'écriture d'un titre (SV-351) : chaque opération sur un calque part
//! par `text_layer_edit`, dans la forme que l'outil lit, et l'échange
//! d'un seul tenant la sauvegarde puis relit le projet, comme un geste
//! (`client/write.rs`).
//!
//! Le projet est celui de la vidéo de test (`bench::TEST_100`) ; les
//! calques nommés n'y sont pas, le bouchon répondant à chaque écriture
//! sans juger : seule la forme du fil est éprouvée ici.

use serde_json::{Value, json};
use svarog_timeline::{TimeRange, Timecode};

use super::bench::{Bench, TestResult, like_main, outcome};
use crate::domain::{Call, Edit, ItemId, LayerChange, LayerOp, Op, TrackId};

/// La réponse de `text_layer_edit` à l'historique de rang `position`.
fn layer_written(position: u64) -> Value {
    json!({
        "created_layer_ids": [],
        "duration": "11/1",
        "duration_display": "00:00:11.000",
        "history_position": position,
    })
}

/// L'outil des calques et la sauvegarde aboutissent ; chaque lecture rend
/// le projet de test.
fn titling(method: &str, params: &Value) -> super::stub::Reply {
    match params["name"].as_str() {
        Some("text_layer_edit") => outcome(&layer_written(1), false),
        Some("project_save") => outcome(&json!({}), false),
        _ => like_main(method, params),
    }
}

/// La famille d'un titre : aucun poste ne la porte, et une famille écrite
/// en dur dans le code, celle d'un poste, ne s'y confondrait pas.
const FAMILY: &str = "Famille d'épreuve";

/// Les quatre écritures d'un titre, sans garde.
fn ops() -> Result<Vec<LayerOp>, Box<dyn std::error::Error>> {
    let layer = ItemId("12".to_owned());
    let span = TimeRange::new(Timecode::new(151, 24)?, Timecode::new(3, 1)?)?;
    Ok(vec![
        LayerOp::Create {
            track: TrackId("10".to_owned()),
            span,
            content: "Titre".to_owned(),
            family: FAMILY.to_owned(),
            preset: None,
        },
        LayerOp::Update {
            layer: layer.clone(),
            change: LayerChange::Content("Bonjour".to_owned()),
        },
        LayerOp::Update {
            layer: layer.clone(),
            change: LayerChange::Range(span),
        },
        LayerOp::Delete { layer },
    ])
}

/// Chaque opération, écrite comme `text_layer_edit` la lit : `op` en tête,
/// les identifiants tels que le serveur les a écrits, l'intervalle par son
/// début et sa durée en `"num/den"`, un `update` d'un seul champ, un titre
/// neuf dans le style de la fenêtre ; et chacune sauvegardée puis relue
/// dans sa session, sans un `timeline_edit`.
///
/// Les mutations qu'elle tue, dans `client/write/request.rs` : l'`update`
/// écrit `create`, que le serveur lirait sans piste ni style ; la famille
/// d'un titre neuf écrite en dur, celle de l'interface sous Windows.
#[test]
fn each_layer_op_leaves_in_the_form_text_layer_edit_reads() -> TestResult {
    let mut bench = Bench::ready(titling)?;
    for op in ops()? {
        let edit = Edit {
            op: Op::Layer(op),
            guard: Vec::new(),
        };
        bench.ask(Call::Write(edit))?;
    }
    let range = json!({ "start": "151/24", "duration": "3/1" });
    let style = json!({
        "font_family": FAMILY, "size_px": 64, "color": "#ffffffff", "align": "center",
    });
    let wire = [
        json!({ "op": "create", "track_id": "10", "range": range, "content": "Titre",
                "style": style }),
        json!({ "op": "update", "layer_id": "12", "content": "Bonjour" }),
        json!({ "op": "update", "layer_id": "12", "range": range }),
        json!({ "op": "delete", "layer_id": "12" }),
    ];
    assert_eq!(bench.arguments("text_layer_edit"), wire);
    let one = [
        "project_open",
        "text_layer_edit",
        "project_save",
        "timeline_inspect",
        "media_list",
        "project_close",
    ];
    assert_eq!(bench.asked(), one.repeat(4));
    Ok(())
}
