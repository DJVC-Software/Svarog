//! `pulse.at: "bars"` (SV-431, SV-432) : la pulsation d'un clip sur les
//! temps forts d'un clip de musique, résolue avant la commande.
//!
//! **Avant la commande, pas dedans** : lire le rythme d'un média passe
//! par l'analyse et son cache (`media_analyze { op: "beats" }`), que le
//! service tient à côté de l'éditeur, et que la commande, qui prête
//! l'éditeur en écriture, ne voit pas — comme le catalogue (`edit.rs`).
//!
//! Les temps forts sont ceux que le clip de musique joue : ceux de sa
//! source, portés sur la piste à sa place et à sa vitesse. Un clip sans
//! temps fort sur sa source est refusé en `invalid_params` : une
//! pulsation vide ne dirait pas que la musique n'avait pas de tempo.

use serde_json::json;
use svarog_project::ProjectService;
use svarog_timeline::{ClipId, Error, Pulse, Timecode};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::rhythm::on_track;

use super::params::{ClipSetting, Edit, Op, Ranked};

/// `edit`, chaque pulsation sur des temps forts résolue.
///
/// # Errors
///
/// `unknown_clip` si le clip de musique n'est pas posé ; ce que l'analyse
/// refuse (`unsupported` pour un média sans son) ; `invalid_params` si la
/// musique n'a aucun temps fort sur ce que le clip joue.
pub(super) fn resolved(service: &mut ProjectService, edit: Edit) -> Result<Edit, ToolError> {
    match edit {
        Edit::One(op) => Ok(Edit::One(beating(service, op)?)),
        Edit::Batch(ops) => ops
            .into_iter()
            .map(|ranked| {
                let op = beating(service, ranked.op)?;
                Ok(Ranked { op, ..ranked })
            })
            .collect::<Result<_, ToolError>>()
            .map(Edit::Batch),
    }
}

/// `op`, sa pulsation sur des temps forts résolue s'il en porte une.
fn beating(service: &mut ProjectService, op: Op) -> Result<Op, ToolError> {
    let Op::SetClip(clip, ClipSetting::Motion(patch)) = op else {
        return Ok(op);
    };
    let Some((strength, music)) = patch.bars() else {
        return Ok(Op::SetClip(clip, ClipSetting::Motion(patch)));
    };
    let pulse = Pulse {
        strength,
        at: bars(service, music)?,
    };
    Ok(Op::SetClip(clip, ClipSetting::Motion(patch.beating(pulse))))
}

/// Les temps forts que joue le clip `music`, en instants de la piste.
fn bars(service: &mut ProjectService, music: ClipId) -> Result<Vec<Timecode>, ToolError> {
    let editor = service.editor().map_err(ToolError::from)?;
    let music_clip = editor
        .timeline()
        .clip(music)
        .map(|(_, clip)| clip.clone())
        .ok_or_else(|| ToolError::from(Error::UnknownClip { clip: music }))?;
    let beats = service
        .media_beats(music_clip.media)
        .map_err(ToolError::from)?;
    let at: Vec<Timecode> = beats
        .bars
        .iter()
        .filter_map(|bar| on_track(&music_clip, *bar))
        .collect();
    if at.is_empty() {
        let message = "motion.pulse.at : la musique n'a aucun temps fort sur ce que le clip joue";
        return Err(tool_error(INVALID_PARAMS, message)
            .with_details(json!({ "parameter": "motion.pulse.at" })));
    }
    Ok(at)
}
