//! `snap` (SV-452) : le début d'un calque posé sur un temps, une mesure ou
//! un drop de la musique, sa durée gardée, avant la commande — comme
//! `timeline_edit` (`timeline/edit/snap.rs`), dont la réponse a la même
//! forme : `snapped`, présent seulement quand l'appel aimante. Sous
//! `snap: "frame"`, c'est l'intervalle entier qui passe sur la grille.
//!
//! Un `update` sans `range` aimante le calque où il est : lu sur la
//! timeline d'avant l'appel. Un calque inconnu passe tel quel, et la
//! commande le refuse en `unknown_layer`.

use serde_json::{Value, json};
use svarog_project::ProjectService;
use svarog_timeline::{Error, TimeRange};

use crate::error::ToolError;
use crate::tools::rhythm::{self, Rounding, Snap};
use crate::tools::timeline::failed;

use super::params::Op;

/// Une opération du lot, et la valeur de `op` qui la nomme.
type Ranked = (String, Op);

/// Les opérations du lot aimantées, et ce que l'aimant en a dit.
type Resolved = (Vec<Ranked>, Vec<Value>);

/// `op`, son début aimanté posé, et ce que l'aimant en a dit.
///
/// # Errors
///
/// Ceux de [`rhythm::snap`] ; `overflow` si l'intervalle déplacé ne
/// s'écrit pas.
pub(super) fn placed(
    service: &mut ProjectService,
    op: Op,
) -> Result<(Op, Option<Value>), ToolError> {
    match op {
        Op::Create(track, mut draft) => {
            let Some(snap) = draft.snap.take() else {
                return Ok((Op::Create(track, draft), None));
            };
            let (range, report) = moved(service, snap, draft.range)?;
            draft.range = range;
            Ok((Op::Create(track, draft), Some(report)))
        }
        Op::Update(layer, mut changes) => {
            let Some(snap) = changes.snap.take() else {
                return Ok((Op::Update(layer, changes), None));
            };
            let editor = service.editor().map_err(ToolError::from)?;
            let current = editor.timeline().layer(layer).map(|(_, it)| it.range);
            let Some(range) = changes.range.or(current) else {
                return Ok((Op::Update(layer, changes), None));
            };
            let (range, report) = moved(service, snap, range)?;
            changes.range = Some(range);
            Ok((Op::Update(layer, changes), Some(report)))
        }
        Op::Delete(_) => Ok((op, None)),
    }
}

/// Chaque opération du lot `ops`, son début aimanté posé ; ce que l'aimant
/// en a dit, avec le rang `index`.
///
/// # Errors
///
/// `batch_failed` qui porte ceux de [`placed`] et le rang.
pub(super) fn placed_all(
    service: &mut ProjectService,
    ops: Vec<Ranked>,
) -> Result<Resolved, ToolError> {
    let mut said = Vec::new();
    let mut placed_ops = Vec::with_capacity(ops.len());
    for (index, (name, op)) in ops.into_iter().enumerate() {
        let (op, report) = placed(service, op).map_err(|why| failed(index, &name, &why))?;
        said.extend(report.map(|mut report| {
            report["index"] = json!(index);
            report
        }));
        placed_ops.push((name, op));
    }
    Ok((placed_ops, said))
}

/// `range` déplacé pour que son début tombe où `snap` le pose ; sous
/// `snap: "frame"`, son début et sa durée arrondis à la trame (SV-474).
fn moved(
    service: &mut ProjectService,
    snap: Snap,
    range: TimeRange,
) -> Result<(TimeRange, Value), ToolError> {
    if snap.is_frame() {
        let editor = service.editor().map_err(ToolError::from)?;
        let mut rounding = Rounding::new(editor.timeline().settings().frame_rate());
        let range = rounding.range(range).map_err(ToolError::from)?;
        return Ok((range, rounding.report()));
    }
    let snapped = rhythm::snap(service, snap, range.start())?;
    let range = TimeRange::new(snapped.at(), range.duration())
        .map_err(|why: Error| ToolError::from(why))?;
    Ok((range, snapped.report()))
}
