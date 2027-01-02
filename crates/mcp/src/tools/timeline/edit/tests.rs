//! Les vingt-trois opérations sur une timeline de référence, sans projet ni
//! processus.
//!
//! L'outil est trois choses : lire des chaînes, appeler le domaine, rendre
//! ce qu'il a dit. Les deux premières se jouent ici, sur un [`Editor`]
//! construit à la main — pas de ffmpeg, pas de fichier, pas de fixture à
//! générer, et chaque opération éprouvée pour elle-même. Ce qui tient au
//! protocole — le refus hors schéma, l'absence de projet, la route publiée
//! — est dans `session.rs`, sur une vraie session ; le retour de chacune
//! des six formes de SV-272 par `timeline_undo`, dans `undone.rs`, et
//! celui des trois gestes de SV-274, dans `grouped.rs`.
//!
//! Le catalogue est bâti des médias que la fixture nomme, chacun long d'une
//! minute : les fixtures jouent des clips de quelques secondes, et une
//! minute laisse de la place à un rognage comme à un glissement sans que la
//! source s'épuise — ce que l'on éprouve à part, en le demandant.

use std::error::Error as StdError;
use std::num::NonZeroUsize;

use serde_json::{Value, json};
use svarog_timeline::{
    ClipId, Editor, MediaCatalog, MediaRef, TimeRange, Timecode, Timeline, TrackId, fixtures,
};

use crate::error::ToolError;
use crate::tools::timeline::params::InspectParams;
use crate::tools::timeline::rank::Rank;

use super::apply;
use super::params::EditParams;
use super::report::{Done, report};

mod balancing;
mod batched;
mod cutting;
mod extending;
mod fading;
mod generated;
mod gesturing;
mod grading;
mod grouped;
mod guided;
mod keying;
mod linking;
mod marking;
mod mixing;
mod moving;
mod naming;
mod passing;
mod picturing;
mod placing;
mod refusals;
mod rounding;
mod scrapping;
mod seen;
mod session;
mod settings;
mod sfx;
mod shifting;
mod sounded;
mod sounding;
mod splitting;
mod stale;
mod steadied;
mod timing;
mod transforming;
mod undone;

type TestResult = Result<(), Box<dyn StdError>>;

/// Profondeur d'historique des tests : plus que ce qu'aucun d'eux n'écrit,
/// pour que l'oubli du plus ancien ne s'en mêle pas.
const DEPTH: usize = 64;

/// Durée des médias du catalogue de test.
const MINUTE: i64 = 60;

/// Un éditeur sur `timeline`, et le catalogue de ses médias.
fn editing(timeline: Timeline) -> Result<(Editor, MediaCatalog), Box<dyn StdError>> {
    let catalog = catalog(&timeline)?;
    let depth = NonZeroUsize::new(DEPTH).ok_or("profondeur nulle")?;
    Ok((Editor::new(timeline, depth), catalog))
}

/// Les médias que `timeline` nomme, chacun d'une minute.
fn catalog(timeline: &Timeline) -> Result<MediaCatalog, Box<dyn StdError>> {
    let mut catalog = MediaCatalog::new();
    let duration = Timecode::new(MINUTE, 1)?;
    for track in timeline.tracks() {
        for clip in track.clips().values() {
            catalog.insert(MediaRef {
                id: clip.media,
                duration,
                has_video: true,
                audio_channels: 2,
                frame_rate: None,
            });
        }
    }
    Ok(catalog)
}

/// L'opération `arguments` appliquée à `editor` : la réponse de l'outil.
fn edit(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let params: EditParams = serde_json::from_value(arguments)?;
    let created = apply(editor, catalog, params.op()?)?;
    Ok(report(&Done::new(created, editor)))
}

/// Le refus que `arguments` provoque, quelle que soit sa frontière.
fn refusal(
    editor: &mut Editor,
    catalog: &MediaCatalog,
    arguments: Value,
) -> Result<ToolError, Box<dyn StdError>> {
    let params: EditParams = serde_json::from_value(arguments)?;
    let op = match params.op() {
        Ok(op) => op,
        Err(refused) => return Ok(refused),
    };
    match apply(editor, catalog, op) {
        Ok(_) => Err("opération acceptée".into()),
        Err(refused) => Ok(refused.into()),
    }
}

/// Le premier clip de la première piste : celui que les fixtures posent en
/// zéro.
fn first_clip(editor: &Editor) -> Result<ClipId, Box<dyn StdError>> {
    let track = editor
        .timeline()
        .tracks()
        .first()
        .ok_or("timeline sans piste")?;
    Ok(track.clips().values().next().ok_or("piste sans clip")?.id)
}

/// L'identifiant de la première piste.
fn first_track(editor: &Editor) -> Result<TrackId, Box<dyn StdError>> {
    Ok(editor
        .timeline()
        .tracks()
        .first()
        .ok_or("timeline sans piste")?
        .id())
}

/// Le média que joue le premier clip, en chaîne décimale.
fn first_media(editor: &Editor) -> Result<String, Box<dyn StdError>> {
    let track = editor
        .timeline()
        .tracks()
        .first()
        .ok_or("timeline sans piste")?;
    let clip = track.clips().values().next().ok_or("piste sans clip")?;
    Ok(serde_json::to_value(clip.media)?.to_string())
}

/// La timeline de référence à deux clips bout à bout.
fn cut() -> Result<Timeline, Box<dyn StdError>> {
    Ok(fixtures::simple_cut()?)
}

/// La durée de la timeline, en `"num/den"`.
fn duration(editor: &Editor) -> Result<String, Box<dyn std::error::Error>> {
    Ok(serde_json::to_value(editor.timeline().duration())?
        .as_str()
        .unwrap_or_default()
        .to_owned())
}

/// Les clips de la première piste, par position croissante.
fn clips(editor: &Editor) -> Vec<(Timecode, TimeRange)> {
    editor
        .timeline()
        .tracks()
        .first()
        .map(|track| {
            track
                .clips()
                .values()
                .map(|clip| (clip.position, clip.source))
                .collect()
        })
        .unwrap_or_default()
}

/// L'état de `editor` tel que `timeline_inspect` le rend, sans filtre.
///
/// Par l'adaptateur de lecture, et non par la timeline en direct : ce
/// qu'une écriture laisse ne compte que si l'agent le relit, et un test
/// qui court-circuiterait `timeline_inspect` ne garderait pas ce chemin-là.
fn page(editor: &Editor) -> Result<Value, Box<dyn StdError>> {
    let params: InspectParams = serde_json::from_value(json!({}))?;
    Ok(crate::tools::timeline::inspect(
        editor.timeline(),
        &Rank::of(editor),
        &params.query()?,
    )?)
}

/// Les identifiants de clips que la réponse dit avoir créés.
fn created(response: &Value) -> Vec<String> {
    response["created_clip_ids"]
        .as_array()
        .map(|ids| {
            ids.iter()
                .map(|id| id.as_str().unwrap_or_default().to_owned())
                .collect()
        })
        .unwrap_or_default()
}
