//! Le lot de `text_layer_edit` (SV-441) : des opérations sur les calques
//! jouées dans l'ordre, tout ou rien, en un seul pas d'historique — celui
//! de `timeline_edit` (SV-403), dont il reprend la forme et les refus.
//!
//! Chaque élément est un appel seul, lu à son rang ; un lot dans un lot
//! est refusé (`nested_batch`). Un titre par appel coûtait une requête et
//! une réponse par titre : un épisode en pose trois ou quatre d'un coup.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value};
use svarog_project::ProjectService;
use svarog_timeline::{BatchRefusal, Editor, LayerId};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::timeline::{MAX_OPS, failed, nested, too_large};

use super::params::{Op, TextLayerParams};
use super::report::Done;

/// Paramètres de `batch`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct BatchParams {
    /// Opérations jouées dans l'ordre, chacune sur l'état que les
    /// précédentes laissent : chaque élément porte op et ses champs, comme
    /// un appel seul, batch excepté. 256 au plus. Un refus au rang k
    /// n'écrit rien (`batch_failed`, `details.index`, `details.op`,
    /// `details.source`). Les calques créés sont rendus dans l'ordre.
    #[schemars(length(max = MAX_OPS))]
    ops: Vec<Map<String, Value>>,
}

/// Une opération du lot, et la valeur de `op` qui la nomme.
type Ranked = (String, Op);

impl BatchParams {
    /// Les opérations du lot, chacune lue et jugée à son rang.
    ///
    /// # Errors
    ///
    /// `batch_too_large` au-delà de [`MAX_OPS`] ; `batch_failed` sur la
    /// première opération refusée, le refus en source.
    pub(super) fn ranked(self) -> Result<Vec<Ranked>, ToolError> {
        if self.ops.len() > MAX_OPS {
            return Err(too_large(self.ops.len()));
        }
        self.ops
            .into_iter()
            .enumerate()
            .map(|(index, written)| {
                let name = written
                    .get("op")
                    .and_then(Value::as_str)
                    .unwrap_or_default()
                    .to_owned();
                read(written)
                    .map(|op| (name.clone(), op))
                    .map_err(|why| failed(index, &name, &why))
            })
            .collect()
    }
}

/// L'opération que `written` écrit.
fn read(written: Map<String, Value>) -> Result<Op, ToolError> {
    match serde_json::from_value::<TextLayerParams>(Value::Object(written)) {
        Ok(TextLayerParams::Batch(_)) => Err(nested()),
        Ok(params) => params.op(),
        Err(why) => Err(tool_error(
            INVALID_PARAMS,
            format!("paramètres hors schéma : {why}"),
        )),
    }
}

/// Joue `ops` en un pas sur le projet de `service`.
///
/// # Errors
///
/// `batch_failed` sur la première opération que le domaine refuse, son
/// rang et son refus en détails ; ce que la commande refuse d'autre.
pub(super) fn play(service: &mut ProjectService, ops: Vec<Ranked>) -> Result<Done, ToolError> {
    let names: Vec<String> = ops.iter().map(|(name, _)| name.clone()).collect();
    let mut refused = None;
    let done = service.command(|editor| {
        let created = editor
            .batch(
                ops.into_iter()
                    .map(|(_, op)| move |editor: &mut Editor| super::apply(editor, op)),
            )
            .map_err(|refusal: BatchRefusal| {
                refused = Some((refusal.index, refusal.source.clone()));
                refusal.source
            })?;
        let created: Vec<LayerId> = created.into_iter().flatten().collect();
        Ok(Done::new(created, editor))
    });
    done.map_err(|why| match refused {
        Some((index, source)) => {
            let name = names.get(index).map_or("", String::as_str);
            failed(index, name, &ToolError::from(source))
        }
        None => ToolError::from(why),
    })
}
