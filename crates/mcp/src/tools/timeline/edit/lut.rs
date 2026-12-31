//! La LUT de `set_clip { effects: { lut } }` (SV-446), jugée avant la
//! commande : son chemin passe la porte des racines (SV-164), puis le
//! fichier est lu et jugé (`check_cube`). Un fichier absent, trop gros
//! ou mal formé est refusé en `invalid_params`, **son chemin dans le
//! message** : il est sous une racine, l'agent l'a écrit, et c'est lui
//! qu'il faut corriger.
//!
//! Le projet garde le chemin tel que l'agent l'a écrit, comme celui d'un
//! média : le fichier n'est ni copié ni réécrit.

use std::fs;
use std::path::Path;

use serde_json::json;
use svarog_render::check_cube;

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::roots::Roots;
use crate::tools::paths;

use super::params::{ClipSetting, Edit, Op, Ranked};

/// Le paramètre fautif d'un refus.
const PARAMETER: &str = "effects.lut.path";

/// La taille au-delà de laquelle une LUT n'est pas lue : une LUT de
/// côté 256, le plus grand que `lut3d` accepte, tient en moins.
const MAX_BYTES: u64 = 512 * 1024 * 1024;

/// `edit`, chaque LUT écrite jugée.
///
/// # Errors
///
/// `path_outside_roots` hors des racines ; `invalid_params` pour un
/// fichier introuvable, illisible, trop gros ou mal formé.
pub(super) fn checked(edit: Edit, roots: &Roots) -> Result<Edit, ToolError> {
    match edit {
        Edit::One(op) => Ok(Edit::One(looked(op, roots)?)),
        Edit::Batch(ops) => ops
            .into_iter()
            .map(|ranked| {
                let op = looked(ranked.op, roots)?;
                Ok(Ranked { op, ..ranked })
            })
            .collect::<Result<_, ToolError>>()
            .map(Edit::Batch),
    }
}

/// `op`, sa LUT jugée s'il en écrit une.
fn looked(op: Op, roots: &Roots) -> Result<Op, ToolError> {
    let Op::SetClip(clip, ClipSetting::Picture(changes)) = op else {
        return Ok(op);
    };
    let Some(written) = changes.written_lut() else {
        return Ok(Op::SetClip(clip, ClipSetting::Picture(changes)));
    };
    let path = paths::checked(written, roots, PARAMETER)?;
    let text = path.as_path().to_str().map(str::to_owned);
    let text = text.ok_or_else(|| refused(path.as_path(), "chemin hors UTF-8"))?;
    judge(path.as_path())?;
    Ok(Op::SetClip(
        clip,
        ClipSetting::Picture(changes.checked(text)),
    ))
}

/// Lit et juge la LUT `path`.
fn judge(path: &Path) -> Result<(), ToolError> {
    let size = fs::metadata(path)
        .map_err(|error| refused(path, &format!("introuvable ({error})")))?
        .len();
    if size > MAX_BYTES {
        return Err(refused(path, "fichier trop gros pour une LUT"));
    }
    let text =
        fs::read_to_string(path).map_err(|error| refused(path, &format!("illisible ({error})")))?;
    check_cube(&text).map_err(|defect| refused(path, &defect.to_string()))?;
    Ok(())
}

/// Le refus d'une LUT `path`, sa raison `why`.
fn refused(path: &Path, why: &str) -> ToolError {
    let shown = path.display();
    tool_error(INVALID_PARAMS, format!("{PARAMETER} : {shown} : {why}"))
        .with_details(json!({ "parameter": PARAMETER, "path": shown.to_string() }))
}
