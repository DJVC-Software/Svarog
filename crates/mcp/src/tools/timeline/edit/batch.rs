//! Le lot (SV-403) : chaque opération appliquée comme seule, sous
//! [`Editor::batch`], qui en fait un pas ou n'écrit rien.
//!
//! Le tout-ou-rien est au domaine, comme pour les gestes : ici, on lui
//! passe les opérations, on met bout à bout ce qu'elles créent, et l'on
//! nomme le rang de celle qu'il refuse.

use svarog_timeline::{BatchRefusal, Editor, MediaCatalog, Timeline};

use crate::error::ToolError;

use super::params::{Ranked, failed};
use super::report::Created;
use super::{apply, stale};

/// Joue `ops` sur `editor` en un pas, et rend tout ce qu'elles ont créé,
/// dans leur ordre.
///
/// # Errors
///
/// Le refus de la première opération refusée, et son rang ; rien n'est
/// alors écrit.
pub(super) fn play(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    ops: Vec<Ranked>,
) -> Result<Created, BatchRefusal> {
    let created = editor.batch(
        ops.into_iter()
            .map(|ranked| move |editor: &mut Editor| apply(editor, catalog, ranked.op)),
    )?;
    Ok(created
        .into_iter()
        .fold(Created::nothing(), Created::followed_by))
}

/// La garde `seen` de chaque opération du lot, sur l'état d'avant le lot :
/// celui que l'appelant a lu.
///
/// # Errors
///
/// `batch_failed` sur la première dont le clip a changé, `stale_clip` en
/// source.
pub(super) fn check(timeline: &Timeline, ops: &[Ranked]) -> Result<(), ToolError> {
    for (index, ranked) in ops.iter().enumerate() {
        stale::check(timeline, &ranked.op).map_err(|why| failed(index, &ranked.name, &why))?;
    }
    Ok(())
}
