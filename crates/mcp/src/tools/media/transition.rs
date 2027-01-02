//! `default_transition` (SV-490) : une transition posée sur chaque coupe
//! interne d'un `media_import` coupé en plans, dans le lot même de la pose
//! et des coupes (`placed.rs`), donc dans son pas d'historique : un seul
//! `timeline_undo` défait les plans et leurs transitions.
//!
//! **Par `set_transition`, pas à côté** : chaque transition est une
//! opération du lot de `timeline_edit`, jugée par le domaine comme les
//! autres. Ce module ne fait que dire où les coupes tomberont et quelle
//! durée y poser.
//!
//! **La durée est ramenée, non refusée.** Une transition plus longue que
//! la moitié du plus court des deux plans voisins est ramenée à cette
//! moitié, coupe par coupe, et la réponse nomme chaque coupe ramenée sous
//! `transitions_clamped`. Le refus viendrait après l'import, l'index déjà
//! écrit : un rendu Blender dont un seul plan est bref ne se poserait
//! plus du tout, pour une borne que l'agent ne peut pas calculer sans
//! connaître la durée du média. La moitié garde de la place au plan
//! lui-même entre ses deux transitions.
//!
//! **Les coupes tombent où le lot les posera.** Sous `snap`, chaque
//! instant est aimanté ici par les mêmes fonctions que le lot
//! (`timeline/edit/snap.rs`) : la trame la plus proche, ou le repère de la
//! musique ; sans quoi `set_transition` chercherait une coupe là où il
//! n'y en a pas.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_project::ProjectService;
use svarog_timeline::{Ratio, Timecode};

use crate::error::adapter::{INVALID_PARAMS, UNKNOWN_TRANSITION_SHAPE};
use crate::error::{ToolError, tool_error};
use crate::tools::rhythm::{self, Snap, SnapTo};
use crate::tools::time;
use crate::tools::timeline::TransitionKindParams;

/// Le nom du paramètre, dans les refus.
const PARAMETER: &str = "default_transition";

/// La transition à poser sur chaque coupe de `cuts`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct DefaultTransitionParams {
    /// Forme, celles de `set_transition` : `cross_fade`, `dip_to_black`,
    /// `dip_to_white`, ou une forme de la bibliothèque (`wipe_from_left`,
    /// `slide_from_right`, `push_from_top`, `zoom_in`, `circle_open`,
    /// `dissolve`, `blur`, `pixelize`, `curtain_vertical`…). Inconnue,
    /// refusée en `unknown_transition_shape` avec la liste.
    shape: String,
    /// Durée du mélange, strictement positive : `"num/den"`,
    /// `"HH:MM:SS.mmm"` ou des secondes (`"0.5"`). Au plus la moitié du
    /// plus court des deux plans voisins : au-delà, ramenée à cette moitié
    /// sur cette coupe, et nommée dans `transitions_clamped`.
    duration: String,
}

/// La transition demandée, jugée.
pub(super) struct DefaultTransition {
    shape: String,
    duration: Timecode,
}

/// Les temps de la pose, tels que le lot les écrit, avant l'aimant.
pub(super) struct Shots<'a> {
    /// L'instant de la pose.
    pub(super) start: Timecode,
    /// Les coupes, en temps de la timeline.
    pub(super) cuts: &'a [Timecode],
    /// La durée du média posé.
    pub(super) length: Timecode,
    /// L'aimant du lot.
    pub(super) snap: Option<SnapTo>,
}

impl DefaultTransitionParams {
    /// La transition, sa forme et sa durée jugées.
    ///
    /// # Errors
    ///
    /// `unknown_transition_shape` d'une forme inconnue, avec
    /// `details.available` ; `invalid_time` d'une durée mal écrite ;
    /// `invalid_params` d'une durée nulle ou négative.
    pub(super) fn judged(self) -> Result<DefaultTransition, ToolError> {
        let known = serde_json::from_value::<TransitionKindParams>(json!(self.shape)).is_ok();
        if !known {
            return Err(unknown(&self.shape));
        }
        let duration = time::read(&self.duration, PARAMETER)?;
        if duration <= Timecode::ZERO {
            let message = "default_transition : la durée est strictement positive";
            return Err(
                tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": PARAMETER }))
            );
        }
        Ok(DefaultTransition {
            shape: self.shape,
            duration,
        })
    }
}

impl DefaultTransition {
    /// Les `set_transition` du lot, un par coupe interne de `shots` sur
    /// `track`, et ce que la réponse en dit.
    ///
    /// # Errors
    ///
    /// Ceux de l'aimant (`rhythm::snap`) ; `overflow` du domaine.
    pub(super) fn laid(
        &self,
        track: &str,
        shots: &Shots<'_>,
        service: &mut ProjectService,
    ) -> Result<(Vec<Value>, Map<String, Value>), ToolError> {
        let bounds = landed(shots, service)?;
        let half = Ratio::new(2, 1).map_err(ToolError::from)?;
        let (mut ops, mut clamped) = (Vec::new(), Vec::new());
        for window in bounds.windows(3) {
            let [before, cut, after] = [window[0], window[1], window[2]];
            let shortest = cut.checked_sub(before)?.min(after.checked_sub(cut)?);
            let most = shortest.checked_div(half)?;
            let mut duration = self.duration;
            if most > Timecode::ZERO && duration > most {
                duration = most;
                clamped.push(json!({ "at": time::compact(cut), "duration": time::compact(most) }));
            }
            ops.push(json!({
                "op": "set_transition", "track": track, "at": time::compact(cut),
                "kind": self.shape, "duration": time::compact(duration),
            }));
        }
        let said = Map::from_iter([
            ("transitions_set".to_owned(), json!(ops.len())),
            ("transitions_clamped".to_owned(), Value::Array(clamped)),
        ]);
        Ok((ops, said))
    }
}

/// Les bornes des plans sur la timeline, aimantées comme le lot le fera :
/// le début de la pose, chaque coupe, la fin, triés et sans doublon.
fn landed(shots: &Shots<'_>, service: &mut ProjectService) -> Result<Vec<Timecode>, ToolError> {
    let start = snapped(shots.start, shots.snap, service)?;
    let mut bounds = vec![start, start.checked_add(shots.length)?];
    for cut in shots.cuts {
        bounds.push(snapped(*cut, shots.snap, service)?);
    }
    bounds.sort_unstable();
    bounds.dedup();
    Ok(bounds)
}

/// `at` aimanté par `snap`, comme `timeline/edit/snap.rs` le fait d'une
/// position : la trame la plus proche, ou le repère de la musique.
fn snapped(
    at: Timecode,
    snap: Option<SnapTo>,
    service: &mut ProjectService,
) -> Result<Timecode, ToolError> {
    match snap {
        None => Ok(at),
        Some(SnapTo::Frame) => {
            let editor = service.editor().map_err(ToolError::from)?;
            let rate = editor.timeline().settings().frame_rate();
            Ok(rhythm::nearest_frame(at, rate)?)
        }
        Some(to) => match Snap::read(Some(to), None)? {
            Some(snap) => Ok(rhythm::snap(service, snap, at)?.at()),
            None => Ok(at),
        },
    }
}

/// Le refus d'une forme inconnue, qui liste les formes connues.
fn unknown(shape: &str) -> ToolError {
    let available = shapes();
    let message = format!(
        "default_transition : forme « {shape} » inconnue ; connues : {}",
        available.join(", ")
    );
    tool_error(UNKNOWN_TRANSITION_SHAPE, message).with_details(json!({
        "parameter": PARAMETER, "shape": shape, "available": available,
    }))
}

/// Les formes du cœur que `set_transition` accepte, lues du schéma qu'il
/// publie : une seule écriture, l'énumération. Depuis la référence d'une
/// extension (SV-552), ce schéma est un `anyOf` : ses noms du cœur sont
/// les seules variantes qui portent un `const`.
fn shapes() -> Vec<String> {
    let schema = schemars::schema_for!(TransitionKindParams);
    let schema = schema.as_value();
    schema
        .get("oneOf")
        .or_else(|| schema.get("anyOf"))
        .and_then(Value::as_array)
        .map(|variants| {
            variants
                .iter()
                .filter_map(|variant| variant.get("const")?.as_str().map(str::to_owned))
                .collect()
        })
        .unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Chaque forme que le refus liste est acceptée, et il en liste autant
    /// que la bibliothèque en porte.
    #[test]
    fn the_listed_shapes_are_the_accepted_ones() {
        let listed = shapes();
        assert_eq!(listed.len(), 23, "{listed:?}");
        for shape in &listed {
            assert!(
                serde_json::from_value::<TransitionKindParams>(json!(shape)).is_ok(),
                "{shape}"
            );
        }
    }
}
