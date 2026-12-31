//! `snap` (SV-452) : la position d'un `insert`, d'un `overwrite`, d'un
//! `split`, d'un `move` ou d'un `set_marker` posée sur un temps, une
//! mesure ou un drop de la musique, avant la commande, comme
//! `pulse.at: "bars"` (`bars.rs`) ; ou, sous `snap: "frame"` (SV-474),
//! tous ses temps arrondis à la trame la plus proche.
//!
//! Ce que l'aimant a fait se rend dans `snapped`, une entrée par position
//! aimantée — son rang `index` dans un lot —, et seulement quand l'appel
//! en demande une : la réponse des autres appels ne change pas.

use serde_json::{Value, json};
use svarog_project::ProjectService;
use svarog_timeline::{Error, Timecode};

use crate::error::ToolError;
use crate::tools::rhythm::{self, Rounding};

use super::params::{Edit, Op, Ranked, Span, failed};

/// `edit`, chaque position aimantée posée, et ce que l'aimant en a dit.
///
/// # Errors
///
/// Ceux de [`rhythm::snap`] ; dans un lot, `batch_failed` qui les porte
/// avec le rang.
pub(super) fn resolved(
    service: &mut ProjectService,
    edit: Edit,
) -> Result<(Edit, Vec<Value>), ToolError> {
    let mut said = Vec::new();
    match edit {
        Edit::One(op) => {
            let (op, report) = placed(service, op)?;
            said.extend(report);
            Ok((Edit::One(op), said))
        }
        Edit::Batch(ops) => {
            let mut placed_ops = Vec::with_capacity(ops.len());
            for (index, Ranked { name, op }) in ops.into_iter().enumerate() {
                let (op, report) = placed(service, op).map_err(|why| failed(index, &name, &why))?;
                said.extend(report.into_iter().map(|mut report| {
                    report["index"] = json!(index);
                    report
                }));
                placed_ops.push(Ranked { name, op });
            }
            Ok((Edit::Batch(placed_ops), said))
        }
    }
}

/// `op`, sa position aimantée posée s'il en porte une ; ses temps
/// arrondis à la trame sous `snap: "frame"` (SV-474).
fn placed(service: &mut ProjectService, op: Op) -> Result<(Op, Vec<Value>), ToolError> {
    let Op::Snapped(op, snap) = op else {
        return Ok((op, Vec::new()));
    };
    let mut op = *op;
    if snap.is_frame() {
        let editor = service.editor().map_err(ToolError::from)?;
        let mut rounding = Rounding::new(editor.timeline().settings().frame_rate());
        rounded(&mut op, &mut rounding).map_err(ToolError::from)?;
        return Ok((op, vec![rounding.report()]));
    }
    let mut said = Vec::new();
    for at in positions(&mut op) {
        let snapped = rhythm::snap(service, snap, *at)?;
        *at = snapped.at();
        said.push(snapped.report());
    }
    Ok((op, said))
}

/// Les positions que `snap` aimante dans `op`.
fn positions(op: &mut Op) -> Vec<&mut Timecode> {
    match op {
        Op::Insert(pending, ..) | Op::Overwrite(pending, _) => vec![&mut pending.at],
        Op::Split(_, ats) => ats.iter_mut().collect(),
        Op::Move(_, _, at) => vec![at],
        Op::SetMarker(marker) => vec![&mut marker.at],
        _ => Vec::new(),
    }
}

/// Chaque temps de `op` sur la trame la plus proche : ses positions, et
/// pour une pose, le début et la durée de sa source.
fn rounded(op: &mut Op, rounding: &mut Rounding) -> Result<(), Error> {
    if let Op::Insert(pending, ..) | Op::Overwrite(pending, _) = op {
        pending.source = match pending.source {
            Span::Written(range) => Span::Written(rounding.range(range)?),
            Span::Rest(start) => Span::Rest(start.map(|at| rounding.time(at)).transpose()?),
            Span::Frozen(at, hold) => Span::Frozen(rounding.time(at)?, rounding.time(hold)?),
        };
    }
    for at in positions(op) {
        *at = rounding.time(*at)?;
    }
    Ok(())
}
