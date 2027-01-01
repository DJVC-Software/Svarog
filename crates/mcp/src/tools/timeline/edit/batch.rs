//! Le lot (SV-403) : chaque opération appliquée comme seule, sous
//! [`Editor::batch`], qui en fait un pas ou n'écrit rien.
//!
//! Le tout-ou-rien est au domaine, comme pour les gestes : ici, on lui
//! passe les opérations, on met bout à bout ce qu'elles créent, et l'on
//! nomme le rang de celle qu'il refuse.
//!
//! **Un lot peut écrire le contenu d'un bloc** (SV-526) : le même jeu,
//! sur la timeline de travail que le projet monte du bloc
//! ([`ProjectService::command_in`]), en un pas de l'historique du projet,
//! dont la réponse donne le rang.

use svarog_project::ProjectService;
use svarog_timeline::{BatchRefusal, Editor, MediaCatalog, MediaId, Timeline};

use crate::error::ToolError;

use super::params::{EditParams, Ranked, failed};
use super::report::{Created, Done};
use super::{apply, stale};

/// Le bloc dont le lot `params` écrit le contenu, s'il en nomme un.
///
/// # Errors
///
/// `invalid_id` sur un identifiant mal écrit.
pub(super) fn block(params: &EditParams) -> Result<Option<MediaId>, ToolError> {
    match params {
        EditParams::Batch(batch) => batch.block(),
        _ => Ok(None),
    }
}

/// Joue le lot `ops` par la commande de `service`, sur la timeline du
/// projet ou sur le contenu de `block`, et nomme le rang d'un refus du
/// domaine.
///
/// Le rang ne traverse pas la commande, qui ne connaît que le refus du
/// domaine : il est gardé à côté, avec ce refus, pour envelopper ce dernier
/// directement plutôt que sous le `command` du service.
///
/// # Errors
///
/// `batch_failed` sur le refus d'une opération ; ce que le service refuse
/// d'autre — un bloc inconnu, la sauvegarde automatique — tel quel.
pub(super) fn played(
    service: &mut ProjectService,
    catalog: &MediaCatalog,
    (ops, block): (Vec<Ranked>, Option<MediaId>),
) -> Result<Done, ToolError> {
    let names: Vec<String> = ops.iter().map(|ranked| ranked.name.clone()).collect();
    let mut refused = None;
    let run = |editor: &mut Editor| {
        let created = play(editor, catalog, ops).map_err(|refusal| {
            refused = Some((refusal.index, refusal.source.clone()));
            refusal.source
        })?;
        Ok(Done::new(created, editor))
    };
    let done = match block {
        None => service.command(run),
        // Le rang est celui de l'historique du projet, pas celui de la
        // timeline de travail.
        Some(block) => service.command_in(block, run).and_then(|mut done| {
            done.position = service.editor()?.history_position();
            Ok(done)
        }),
    };
    done.map_err(|why| match refused {
        Some((index, source)) => {
            let name = names.get(index).map_or("", String::as_str);
            failed(index, name, &ToolError::from(source))
        }
        None => ToolError::from(why),
    })
}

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
