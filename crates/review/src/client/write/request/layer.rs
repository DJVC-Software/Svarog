//! `text_layer_edit` d'un titre de la fenêtre : `create` dans le style de
//! tout titre, et le modèle du panneau « Texte » s'il en porte un
//! (SV-426) ; `update` d'un seul changement, sauf le cadre du moniteur,
//! qui écrit la position et le corps ensemble, et les gestes, l'entrée et
//! la sortie ensemble (SV-427) ; `delete`.

use rmcp::model::{CallToolRequestParams, JsonObject};
use serde_json::{Value, json};
use svarog_timeline::{Animation, Ratio};

use super::{dress, fields, range, style, text};
use crate::domain::{LayerChange, LayerOp, Op, preset_name};

mod styled;

/// `text_layer_edit` portant `op`.
pub(super) fn text_layer(op: &LayerOp) -> CallToolRequestParams {
    let arguments = match op {
        LayerOp::Create {
            track,
            span,
            content,
            family,
            preset,
        } => {
            let mut created = fields([
                ("op", text("create")),
                ("track_id", text(&track.0)),
                ("range", range(*span)),
                ("content", text(content)),
                ("style", style(family)),
            ]);
            if let Some(preset) = preset {
                created.insert("preset".to_owned(), text(preset_name(*preset)));
            }
            created
        }
        LayerOp::Update { layer, change } => {
            let mut updated = fields([("op", text("update")), ("layer_id", text(&layer.0))]);
            updated.extend(changed(change));
            updated
        }
        LayerOp::Delete { layer } => fields([("op", text("delete")), ("layer_id", text(&layer.0))]),
    };
    CallToolRequestParams::new("text_layer_edit").with_arguments(arguments)
}

/// Le lot de `text_layer_edit` qui porte `ops`, s'ils ne sont tous que
/// des calques (SV-473) ; aucun sinon, et le lot part par `timeline_edit`.
pub(super) fn layers(ops: &[Op]) -> Option<CallToolRequestParams> {
    let written: Option<Vec<Value>> = ops
        .iter()
        .map(|op| match op {
            Op::Layer(layer) => text_layer(layer).arguments.map(Value::Object),
            _ => None,
        })
        .collect();
    let arguments = fields([("op", text("batch")), ("ops", Value::Array(written?))]);
    Some(CallToolRequestParams::new("text_layer_edit").with_arguments(arguments))
}

/// Les champs qu'un `update` écrit pour `change`.
fn changed(change: &LayerChange) -> JsonObject {
    let (name, value) = match change {
        LayerChange::Content(content) => ("content", text(content)),
        LayerChange::Range(span) => ("range", range(*span)),
        LayerChange::Dress(dress) => dress::field(dress),
        LayerChange::Styling(styling) => return styled::fields(styling, moved),
        LayerChange::Motion(motion) => {
            return fields([
                ("entrance", moved(motion.entrance)),
                ("exit", moved(motion.exit)),
            ]);
        }
        LayerChange::Frame { position, size } => {
            let (x, y) = *position;
            return fields([
                ("position", json!({ "x": fraction(x), "y": fraction(y) })),
                ("style", json!({ "size_px": size })),
            ]);
        }
    };
    fields([(name, value)])
}

/// Un geste comme `text_layer_edit` le lit, sa durée en `"num/den"` ;
/// `{ "kind": "none" }` sans geste (SV-427).
fn moved(animation: Option<Animation>) -> Value {
    animation.map_or_else(
        || json!({ "kind": "none" }),
        |animation| {
            let duration = animation.duration();
            json!({
                "kind": animation.kind,
                "duration": format!("{}/{}", duration.num(), duration.den()),
            })
        },
    )
}

/// `ratio` en `"num/den"`.
fn fraction(ratio: Ratio) -> Value {
    Value::from(format!("{}/{}", ratio.num(), ratio.den()))
}
