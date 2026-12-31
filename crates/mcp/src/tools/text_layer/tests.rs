//! Les trois opérations sur la timeline de référence à calques, sans projet
//! ni processus, puis par le protocole (`session.rs`).
//!
//! Comme pour `timeline_edit` (`timeline/edit/tests.rs`) : lire des
//! chaînes et appeler le domaine se jouent sur un [`Editor`] bâti à la
//! main, où le calque écrit se relit **entier** — style, ancre, position —,
//! ce que `timeline_inspect` ne montre pas. Ce qui tient au protocole — le
//! refus hors schéma, l'absence de projet, le refus niché sous `command`,
//! les noms que `timeline_undo` rend — tourne sur une vraie session.
//!
//! La timeline est `fixtures::with_text_layers` : « V1 », vidéo, deux clips
//! en `[0, 5)` ; « Titres », texte, un titre en `[0, 2)` et un tiers
//! inférieur contouré de noir en `[2, 5)`, ancré en bas au centre, en
//! `(1/2, 9/10)`. Les valeurs attendues des épreuves sont écrites en
//! littéraux, jamais relues des constantes que l'outil applique.

use std::error::Error as StdError;
use std::num::NonZeroUsize;

use serde::Serialize;
use serde_json::{Value, json};
use svarog_timeline::{Editor, LayerId, TextLayer, TrackId, TrackKind, fixtures};

use crate::error::ToolError;

use super::apply;
use super::params::TextLayerParams;
use super::report::{Done, report};

mod creating;
mod malformed;
mod moving;
mod refusals;
mod session;
mod styling;
mod updating;

type TestResult = Result<(), Box<dyn StdError>>;

/// Profondeur d'historique des tests : plus que ce qu'aucun d'eux n'écrit.
const DEPTH: usize = 64;

/// Un éditeur sur la timeline de référence à calques.
fn editing() -> Result<Editor, Box<dyn StdError>> {
    let depth = NonZeroUsize::new(DEPTH).ok_or("profondeur nulle")?;
    Ok(Editor::new(fixtures::with_text_layers()?, depth))
}

/// L'opération `arguments` appliquée à `editor` : la réponse de l'outil.
fn edit(editor: &mut Editor, arguments: Value) -> Result<Value, Box<dyn StdError>> {
    let params: TextLayerParams = serde_json::from_value(arguments)?;
    let created = apply(editor, params.op()?)?;
    Ok(report(&Done::new(created.into_iter().collect(), editor)))
}

/// Le refus que `arguments` provoque, quelle que soit sa frontière, une
/// fois établi qu'il n'a rien écrit : les calques de toute la pile et le
/// rang de l'historique sont relus après lui.
///
/// `apply` est appelé en direct : le code rendu est celui du domaine, nu.
/// L'agent, lui, le lit niché sous `command` ; `session.rs` le mesure.
fn refused(editor: &mut Editor, arguments: Value) -> Result<ToolError, Box<dyn StdError>> {
    let (before, position) = (layers(editor), editor.history_position());
    let named = arguments.to_string();
    let params: TextLayerParams = serde_json::from_value(arguments)?;
    let refusal = match params.op() {
        Ok(op) => match apply(editor, op) {
            Ok(_) => return Err(format!("{named} : opération acceptée").into()),
            Err(refused) => ToolError::from(refused),
        },
        Err(refused) => refused,
    };
    assert_eq!(layers(editor), before, "{named} a écrit : {refusal:?}");
    assert_eq!(editor.history_position(), position, "{named} : {refusal:?}");
    Ok(refusal)
}

/// Un `create` de « Fin » sur `track` en `[start, start + 1)`, blanc à
/// 48 px ; `more` ajoute ou remplace des champs de premier niveau.
fn create_on(track: &str, start: &str, more: &Value) -> Value {
    let mut arguments = json!({
        "op": "create",
        "track_id": track,
        "range": { "start": start, "duration": "1/1" },
        "content": "Fin",
        "style": {
            "font_family": "DejaVu Sans",
            "size_px": 48,
            "color": "#ffffffff",
            "align": "center",
        },
    });
    if let (Some(fields), Some(more)) = (arguments.as_object_mut(), more.as_object()) {
        fields.extend(more.clone());
    }
    arguments
}

/// L'identifiant de la première piste de nature `kind`.
fn track_of(editor: &Editor, kind: TrackKind) -> Result<TrackId, Box<dyn StdError>> {
    Ok(editor
        .timeline()
        .tracks()
        .iter()
        .find(|track| track.kind() == kind)
        .ok_or_else(|| format!("aucune piste {kind:?}"))?
        .id())
}

/// Les calques de toute la pile, dans l'ordre d'empilement puis par
/// instant de début : ce qu'une écriture refusée doit laisser tel quel.
fn layers(editor: &Editor) -> Vec<TextLayer> {
    editor
        .timeline()
        .tracks()
        .iter()
        .flat_map(|track| track.layers().cloned())
        .collect()
}

/// Le calque dont le texte est `content`.
fn layer_saying(editor: &Editor, content: &str) -> Result<TextLayer, Box<dyn StdError>> {
    layers(editor)
        .into_iter()
        .find(|layer| layer.content() == content)
        .ok_or_else(|| format!("aucun calque « {content} »").into())
}

/// Le calque `id`.
fn layer(editor: &Editor, id: LayerId) -> Result<TextLayer, Box<dyn StdError>> {
    editor
        .timeline()
        .layer(id)
        .map(|(_, layer)| layer.clone())
        .ok_or_else(|| format!("calque {id:?} absent").into())
}

/// Le calque que la réponse dit avoir créé, relu sur l'éditeur.
fn created(editor: &Editor, response: &Value) -> Result<TextLayer, Box<dyn StdError>> {
    let ids = response["created_layer_ids"]
        .as_array()
        .ok_or_else(|| format!("identifiants créés absents : {response}"))?;
    let [id] = ids.as_slice() else {
        return Err(format!("un calque créé attendu : {response}").into());
    };
    let raw: u64 = id.as_str().ok_or("identifiant hors chaîne")?.parse()?;
    layer(editor, serde_json::from_value(json!(raw))?)
}

/// Un identifiant du domaine dans la forme que l'outil lit : `"12"`.
fn written(id: impl Serialize) -> Result<String, Box<dyn StdError>> {
    Ok(serde_json::to_value(id)?.to_string())
}
