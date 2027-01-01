//! L'export `OpenTimelineIO` (SV-116) : le projet en JSON OTIO, ce que
//! Resolve, Kdenlive et Premiere lisent.
//!
//! Le texte est un `Timeline.1` : une pile, `tracks`, de `Track.1` dans
//! l'ordre d'empilement — la première au fond, comme OTIO compose —, chaque
//! piste une suite de `Clip.1`, `Gap.1` et `Transition.1` (`track.rs`),
//! les marqueurs en `Marker.2` sur la pile (`marker.rs`), le temps en
//! entiers exacts (`time.rs`), les médias en `file://` (`url.rs`), les
//! calques texte en clips sur un générateur (`text.rs`). Le tout s'écrit
//! par des structures qui sont les schémas OTIO champ pour champ
//! (`item.rs`), `OTIO_SCHEMA` en tête de chaque objet, plutôt que par une
//! valeur JSON assemblée à la main : la forme est vérifiée à la
//! compilation, et ce que le module met dans chaque champ se lit à côté
//! de son nom. Deux espaces d'indentation, un saut de ligne final, comme
//! le fichier `.svarog` ; l'ordre des clés est celui des schémas, tel
//! qu'OTIO les écrit lui-même.
//!
//! Ce qu'OTIO ne sait pas porter va dans `metadata.svarog` de l'objet
//! concerné, sous la forme du fichier `.svarog` : la version de schéma et
//! les réglages sur la timeline, l'identifiant et le verrou d'une piste,
//! l'identifiant, le média et la vitesse exacte d'un clip, la forme d'une
//! transition, l'identifiant d'un marqueur, le calque entier d'un titre.
//! Ne sont pas écrits, faute d'équivalent : de la timeline, les régions et
//! les groupes de liens ; du projet, le glossaire, **l'index des pistes de
//! sous-titres** (`subtitles.rs`) — OTIO ne porte ni le mode d'une piste ni
//! le style d'une incrustation, et le texte n'est de toute façon pas dans
//! le fichier mais dans le répertoire frère, qu'un export n'emporte pas —,
//! les langues source et
//! cible, les dates de création et de modification et la version du
//! logiciel ; de chaque média, son empreinte, son proxy et sa date
//! d'import — l'export en garde le chemin, la durée et les flux. Les
//! calques texte et les titres sont des pistes `Video` ; les pistes de
//! sous-titres de l'index, elles, ne sont pas des pistes de la timeline et
//! ne s'exportent donc nulle part. Pour qui rend, la
//! perte est celle des calques texte, documentée dans `text.rs` ; pour qui
//! relit (SV-117), c'est cette liste.

use std::path::Path;

use serde::Serialize;
use serde_json::{Map, Value};
use svarog_media::MediaIndex;
use svarog_timeline::{FrameRate, TimelineSettings};

use self::marker::Marker;
use self::time::RationalTime;
use self::track::Track;
use crate::domain::Project;
use crate::error::Error;

mod clip_meta;
mod item;
mod marker;
mod nest;
mod read;
#[cfg(test)]
mod tests;
mod text;
mod time;
mod track;
mod track_meta;
mod url;

pub use self::read::{Dropped, DroppedKind, ImportReport, OtioDeps, from_otio};

/// Ce que chaque piste lit du projet : l'index des médias, le répertoire
/// contre lequel un chemin relatif se résout, la grille de temps.
pub(crate) struct Context<'a> {
    media: &'a MediaIndex,
    project_dir: &'a Path,
    grid: FrameRate,
}

/// `Timeline.1`.
#[derive(Serialize)]
struct Timeline<'a> {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: &'a str,
    global_start_time: Option<RationalTime>,
    tracks: Stack,
}

/// `Stack.1` : la pile des pistes, et les marqueurs du montage.
#[derive(Serialize)]
struct Stack {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: &'static str,
    source_range: Option<time::TimeRange>,
    effects: Vec<item::LinearTimeWarp>,
    markers: Vec<Marker>,
    enabled: bool,
    children: Vec<Track>,
}

/// Ce qu'OTIO ne porte pas de la timeline : le schéma qui l'a écrite et
/// ses réglages, base de temps, cadence, résolution.
#[derive(Serialize)]
struct TimelineMeta {
    schema_version: u32,
    settings: TimelineSettings,
}

/// Le projet en JSON OTIO, ses médias résolus contre `project_dir` — le
/// répertoire du fichier `.svarog`, absolu — quand leur chemin est
/// relatif (ADR 0005, « Les chemins »).
///
/// # Errors
///
/// [`Error::OtioTime`] si un instant du montage ne se traduit pas —
/// vitesse nulle, débordement — ; [`Error::OtioMisplaced`] si deux items
/// d'une piste partagent un instant ; [`Error::OtioRelativeMedia`] si le
/// chemin d'un média reste relatif, [`Error::OtioMediaPath`] s'il n'est
/// pas de l'UTF-8 valide ; [`Error::Json`] si une valeur ne s'écrit pas,
/// ce qu'aucune valeur du domaine ne fait.
pub fn to_otio(project: &Project, project_dir: &Path) -> Result<String, Error> {
    let timeline = &project.timeline;
    let ctx = Context {
        media: &project.media,
        project_dir,
        grid: timeline.settings().frame_rate(),
    };
    let end = timeline.duration();
    let root = Timeline {
        schema: "Timeline.1",
        metadata: metadata(TimelineMeta {
            schema_version: project.schema_version(),
            settings: timeline.settings(),
        })?,
        name: &project.metadata.name,
        global_start_time: None,
        tracks: Stack {
            schema: "Stack.1",
            metadata: Value::Object(Map::new()),
            name: "tracks",
            source_range: None,
            effects: Vec::new(),
            markers: timeline
                .markers()
                .iter()
                .map(|marker| marker::export(marker, ctx.grid))
                .collect::<Result<_, _>>()?,
            enabled: true,
            children: timeline
                .tracks()
                .iter()
                .map(|track| track::export(track, end, &ctx))
                .collect::<Result<_, _>>()?,
        },
    };
    let mut text = serde_json::to_string_pretty(&root).map_err(|source| Error::Json { source })?;
    text.push('\n');
    Ok(text)
}

/// `{"svarog": svarog}` : le coin de `metadata` que ce logiciel s'attribue.
fn metadata(svarog: impl Serialize) -> Result<Value, Error> {
    let inner = serde_json::to_value(svarog).map_err(|source| Error::Json { source })?;
    let mut map = Map::new();
    map.insert("svarog".to_owned(), inner);
    Ok(Value::Object(map))
}
