//! Ce que les trois outils rendent d'un rendu : la page de
//! `render_status`, et l'objet d'un rendu, que `render_cancel` rend seul.
//!
//! **Les cinq champs sont toujours là**, à `null` quand ils ne
//! s'appliquent pas : un champ qui apparaît et disparaît est un champ que
//! l'agent teste deux fois. `progress` ne vaut que pour un rendu en cours
//! qui a déjà été mesuré, `result` que pour un rendu fini, `error` que
//! pour un rendu échoué.
//!
//! **Un rendu échoué n'est pas un refus** : `is_error` reste faux,
//! `status` vaut `"failed"` et `error` porte la forme à trois champs de
//! l'ADR 0007. L'appel a réussi ; c'est le rendu qui a échoué, et une
//! page de cinquante rendus dont un a échoué serait sinon tout entière en
//! erreur. `"cancelled"` ne porte pas d'erreur non plus : la file
//! distingue l'arrêt demandé de l'échec sous `Error::Cancelled`, et la
//! CLI (SV-172) en a besoin pour sortir en 4 plutôt qu'en 3.
//!
//! **Un temps s'écrit deux fois** (ADR 0007), et un rapport une seule, en
//! `"num/den"`. La progression n'est donc pas sérialisée par le `derive`
//! du domaine : celui-ci n'écrit `out_time` qu'une fois.
//!
//! **Aucun chemin ne sort d'ici**, comme des outils des médias : d'un
//! rendu fini ne sort que le nom de son fichier. Les racines sont
//! déclarées depuis SV-164, et la sortie d'un rendu est garantie sous l'une
//! d'elles ou sous le dossier provisoire (SV-491) : sous une racine, la
//! forme relative que l'ADR 0007 appelle serait écrivable. Elle ne l'est
//! pas : la rendre pour ce seul rapport aurait donné à l'agent
//! deux grammaires de chemin selon l'outil interrogé. `speech_synthesize`
//! (SV-148) les a fait coexister depuis, en rendant `path` par
//! `Roots::relative`, écart que SV-148 consigne. La dette a un porteur :
//! **SV-262** dans le journal des tickets, qui cite la ligne de l'ADR et
//! nomme la conséquence observable — deux rendus de même nom dans deux
//! sous-répertoires sont indiscernables.

use std::path::Path;

use serde_json::{Map, Value, json};
use svarog_render::{Progress, RenderEntry, RenderId, RenderResult, RenderStatus};
use svarog_timeline::Ratio;

use crate::error::adapter::UNKNOWN_RENDER;
use crate::error::{ToolError, text, tool_error};
use crate::tools::time;

use super::paging::{Page, cursor};

/// La page demandée, et le curseur qui reprendra après elle — `null` sur
/// la dernière page.
///
/// `entries` arrive par identifiant croissant, et la page commence après
/// celui que le curseur nomme : un rendu soumis entre deux appels porte
/// un identifiant supérieur et atterrit sur une page suivante, sans faire
/// ni sauter ni répéter une ligne.
pub(super) fn page(entries: &[RenderEntry], page: &Page) -> Value {
    let mut rest = entries
        .iter()
        .filter(|entry| page.after.is_none_or(|last| entry.id > last));
    let mut last = None;
    let renders: Vec<Value> = rest
        .by_ref()
        .take(page.limit)
        .map(|entry| {
            last = Some(entry.id);
            render(entry)
        })
        .collect();
    // Un rendu de plus derrière la page : il y a une page suivante, et
    // elle reprend après la dernière ligne rendue.
    let next = rest.next().and(last).map(cursor);
    json!({ "renders": renders, "next_cursor": next })
}

/// Un rendu : son nom, son état, et ce que cet état porte.
pub(super) fn render(entry: &RenderEntry) -> Value {
    let (progress, result, error) = match &entry.status {
        RenderStatus::Queued | RenderStatus::Cancelled => (Value::Null, Value::Null, Value::Null),
        // `None` tant qu'aucun bloc n'est arrivé : un zéro serait une
        // mesure inventée, que le domaine a refusé d'écrire.
        RenderStatus::Running(block) => (
            block.as_ref().map_or(Value::Null, measured),
            Value::Null,
            Value::Null,
        ),
        RenderStatus::Done(done) => (Value::Null, outcome(done), Value::Null),
        RenderStatus::Failed(failed) => (
            Value::Null,
            Value::Null,
            json!(ToolError::from(failed.clone())),
        ),
    };
    json!({
        "id": text(entry.id),
        // Le nom de l'état vient du domaine, qui possède ses états : une
        // seconde table ici finirait par diverger de la sienne.
        "status": entry.status.name(),
        "progress": progress,
        "result": result,
        "error": error,
    })
}

/// Un bloc de progression, champ à champ : le `derive` du domaine n'écrit
/// `out_time` qu'une fois, et l'ADR 0007 en veut deux.
fn measured(block: &Progress) -> Value {
    let mut fields = Map::new();
    fields.insert("frame".to_owned(), json!(block.frame));
    fields.insert("fps".to_owned(), rate(block.fps));
    time::write(&mut fields, "out_time", block.out_time);
    fields.insert(
        "percent".to_owned(),
        block
            .percent
            .map_or(Value::Null, |percent| json!(percent.value())),
    );
    fields.insert("speed".to_owned(), rate(block.speed));
    Value::Object(fields)
}

/// Ce qu'un rendu fini a laissé : le nom du fichier écrit, la durée
/// rendue, et le temps qu'il a fallu sur l'horloge du poste.
fn outcome(done: &RenderResult) -> Value {
    let mut fields = Map::new();
    fields.insert("file_name".to_owned(), file_name(&done.path));
    time::write(&mut fields, "duration", done.duration);
    time::write_elapsed(&mut fields, "elapsed", done.elapsed);
    Value::Object(fields)
}

/// Le nom du fichier écrit ; `null` pour un chemin qui n'en a pas.
fn file_name(path: &Path) -> Value {
    path.file_name()
        .map_or(Value::Null, |name| json!(name.to_string_lossy()))
}

/// Une cadence ou une vitesse, `"num/den"` seulement (ADR 0007) ; `null`
/// tant que ffmpeg n'a rien mesuré.
fn rate(value: Option<Ratio>) -> Value {
    // Écrire un `Ratio` n'échoue pas ; si cela arrivait, `null` dirait à
    // l'agent ce qu'une mesure absente lui dit.
    value.map_or(Value::Null, |ratio| {
        serde_json::to_value(ratio).unwrap_or(Value::Null)
    })
}

/// Le refus d'un `render_id` bien formé que la file ne connaît pas.
pub(super) fn unknown_render(id: RenderId) -> ToolError {
    let written = text(id);
    let message = format!(
        "rendu « {} » inconnu de la file",
        written.as_str().unwrap_or_default()
    );
    tool_error(UNKNOWN_RENDER, message).with_details(json!({ "render_id": written }))
}
