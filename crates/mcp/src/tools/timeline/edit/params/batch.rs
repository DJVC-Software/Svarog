//! Le lot de `timeline_edit` (SV-403) : des opérations jouées dans l'ordre,
//! tout ou rien, en un seul pas d'historique.
//!
//! **Chaque élément est un appel seul** — `op` et ses champs, sous la forme
//! que le schéma publie à la racine —, et se lit ici, à son rang : le
//! schéma de l'élément n'est qu'un objet. Le publier par un `$ref` vers la
//! racine le rendrait récursif, ce que des clients qui déplient les schémas
//! ne savent pas finir ; et le recopier doublerait le poids de l'outil. Un
//! élément mal écrit est donc refusé par l'outil, non par le routeur, et
//! ce refus nomme son rang (`batch_failed`, source `invalid_params`).
//!
//! **Ce qu'une opération crée n'est pas nommable par les suivantes** : les
//! éléments sont tous lus avant que le premier ne se joue, et un
//! identifiant n'est connu qu'à la réponse. Ce qui doit nommer un clip
//! créé est un second appel.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};

use crate::error::adapter::{BATCH_FAILED, BATCH_TOO_LARGE, INVALID_PARAMS, NESTED_BATCH};
use crate::error::{ToolError, tool_error};
use crate::tools::ids;
use svarog_timeline::MediaId;

use super::{EditParams, Op};

/// Plafond d'opérations d'un lot : de quoi coller ou déplacer une large
/// sélection, sans garder sans borne les inverses de ce qui sera peut-être
/// refusé.
pub(in crate::tools) const MAX_OPS: usize = 256;

/// Paramètres de `batch`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct BatchParams {
    /// Opérations jouées dans l'ordre, chacune sur l'état que les
    /// précédentes laissent : chaque élément porte op et ses champs, comme
    /// un appel seul, batch excepté. 256 au plus. Un refus au rang k
    /// n'écrit rien (`batch_failed`, `details.index`, `details.op`,
    /// `details.source`). Ce qu'une opération crée n'est pas nommable par
    /// les suivantes ; seen se juge sur l'état d'avant le lot. Les
    /// identifiants créés sont rendus bout à bout, dans l'ordre des
    /// opérations, un clip repris en tête de la suivante une seule fois :
    /// un plan posé puis coupé (split à une liste) rend ses morceaux.
    #[schemars(length(max = MAX_OPS))]
    ops: Vec<Map<String, Value>>,
    /// Le bloc imbriqué dont le lot écrit le contenu, forme décimale de
    /// son `media_id` (`media_list`, `nested`) : les opérations nomment ses
    /// pistes et ses clips, tels que `timeline_inspect {block}` les rend,
    /// et le lot est un pas de l'historique du projet. Le bloc se
    /// pré-rend de nouveau, et sert son ancien fichier jusqu'au neuf.
    /// Refusé par `not_a_block` sur un média qui n'est pas un bloc. Sans
    /// lui, le lot écrit la timeline du projet.
    #[serde(default)]
    block: Option<String>,
}

/// Une opération d'un lot, et le nom que l'appel lui donne.
pub(in crate::tools::timeline::edit) struct Ranked {
    /// La valeur de `op` telle qu'écrite, pour nommer un refus.
    pub(in crate::tools::timeline::edit) name: String,
    /// L'opération.
    pub(in crate::tools::timeline::edit) op: Op,
}

/// Ce qu'un appel de `timeline_edit` demande : une opération, ou un lot.
pub(in crate::tools::timeline::edit) enum Edit {
    /// Une opération seule.
    One(Op),
    /// Des opérations jouées en un pas.
    Batch(Vec<Ranked>),
}

impl BatchParams {
    /// Les éléments du lot tels qu'écrits, qu'`add_sfx` réécrit en place
    /// avant la lecture (SV-476).
    pub(in crate::tools::timeline::edit) fn written_mut(&mut self) -> &mut [Map<String, Value>] {
        &mut self.ops
    }

    /// Les opérations du lot, chacune lue et jugée à son rang.
    ///
    /// # Errors
    ///
    /// `batch_too_large` au-delà de [`MAX_OPS`] ; `batch_failed` sur la
    /// première opération refusée, le refus en source.
    pub(in crate::tools::timeline::edit) fn ranked(self) -> Result<Vec<Ranked>, ToolError> {
        if self.ops.len() > MAX_OPS {
            return Err(too_large(self.ops.len()));
        }
        self.ops
            .into_iter()
            .enumerate()
            .map(|(index, written)| read(written).map_err(|(name, why)| failed(index, &name, &why)))
            .collect()
    }
}

impl BatchParams {
    /// Le bloc dont le lot écrit le contenu (SV-526) ; `None` pour la
    /// timeline du projet.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur un identifiant mal écrit.
    pub(in crate::tools::timeline::edit) fn block(&self) -> Result<Option<MediaId>, ToolError> {
        self.block
            .as_deref()
            .map(|written| ids::read(written, "block"))
            .transpose()
    }

    /// Les opérations telles qu'écrites, que l'import des chemins lit.
    pub(in crate::tools::timeline::edit) fn ops(&self) -> &[Map<String, Value>] {
        &self.ops
    }

    /// Les opérations telles qu'écrites, que l'import des chemins réécrit.
    pub(in crate::tools::timeline::edit) fn ops_mut(&mut self) -> &mut [Map<String, Value>] {
        &mut self.ops
    }
}

/// L'opération que `written` écrit, ou son nom et son refus.
fn read(written: Map<String, Value>) -> Result<Ranked, (String, ToolError)> {
    let name = written
        .get("op")
        .and_then(Value::as_str)
        .unwrap_or_default()
        .to_owned();
    serde_json::from_value::<EditParams>(Value::Object(written))
        .map_err(|why| tool_error(INVALID_PARAMS, format!("paramètres hors schéma : {why}")))
        .and_then(EditParams::op)
        .map(|op| Ranked {
            name: name.clone(),
            op,
        })
        .map_err(|why| (name, why))
}

/// Le refus d'un lot de `len` opérations, au-delà de [`MAX_OPS`] ;
/// `text_layer_edit` le partage (SV-441).
pub(in crate::tools) fn too_large(len: usize) -> ToolError {
    tool_error(
        BATCH_TOO_LARGE,
        format!("lot de {len} opérations, {MAX_OPS} au plus"),
    )
    .with_details(json!({ "max": MAX_OPS }))
}

/// Le refus de l'opération `name` de rang `index`, qui enveloppe `source`.
pub(in crate::tools) fn failed(index: usize, name: &str, source: &ToolError) -> ToolError {
    let message = format!(
        "opération {index} du lot ({name}) refusée : {}",
        source.message
    );
    tool_error(BATCH_FAILED, message)
        .with_details(json!({ "index": index, "op": name, "source": source }))
}

/// Un lot dans un lot.
pub(in crate::tools) fn nested() -> ToolError {
    tool_error(NESTED_BATCH, "un lot ne contient pas de lot")
}
