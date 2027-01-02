//! Une piste svarog en `Track.1` : ses clips et ses calques en séquence.
//!
//! OTIO n'a pas de position. Une piste y est une suite d'items dont les
//! durées s'additionnent, et une transition, entre deux items, ne dure
//! rien. Une piste svarog pose chaque clip à un instant ; l'export met un
//! `Gap.1` là où elle ne porte rien — avant le premier item, entre deux
//! qui ne se touchent pas, après le dernier —, pour que toutes les pistes
//! OTIO aient la même longueur, ce qu'`otiostat` vérifie. Une vitesse
//! autre que la normale fait exception : la plage écrite est celle du
//! média (`media_clip`), et OTIO, qui ne compose pas les effets de temps
//! dans ses durées, calcule alors une longueur de piste qui n'est plus
//! celle de la timeline. Aucune fixture de référence n'a de vitesse. Une
//! transition posée sur la coupe `at` se glisse devant le clip qui y
//! commence, le domaine garantissant que le précédent y finit. Les
//! calques d'une piste `Text` sont des clips comme les autres
//! (`text.rs`) ; s'ils partagent un instant avec un clip de la même
//! piste, il n'y a pas de séquence et l'export le dit.
//!
//! `kind` ne connaît que `Video` et `Audio` : les calques et les
//! sous-titres sont de l'image, la nature svarog reste dans `metadata` ;
//! `enabled` est l'inverse de `muted`, le verrou n'a pas d'équivalent.

use serde::Serialize;
use serde_json::Value;
use svarog_timeline::{MediaId, Ratio, Timecode, TrackId, TrackKind, TransitionKind};

use super::clip_meta::ClipMeta;
use super::item::{Clip, Gap, Item, LinearTimeWarp, MediaReference, Transition};
use super::marker::Marker;
use super::time::{RationalTime, TimeRange};
use super::track_meta::TrackMeta;
use super::{Context, metadata, nest, text, url};
use crate::error::Error;

/// `Track.1`.
#[derive(Debug, Serialize)]
pub(super) struct Track {
    #[serde(rename = "OTIO_SCHEMA")]
    schema: &'static str,
    metadata: Value,
    name: String,
    source_range: Option<TimeRange>,
    effects: Vec<LinearTimeWarp>,
    markers: Vec<Marker>,
    enabled: bool,
    children: Vec<Item>,
    kind: &'static str,
}

/// Ce qu'OTIO ne porte pas d'une transition : sa forme.
#[derive(Serialize)]
struct TransitionMeta {
    kind: TransitionKind,
}

/// Un item et sa place sur la piste svarog, avant la mise en séquence.
pub(super) struct Placed {
    pub(super) range: svarog_timeline::TimeRange,
    pub(super) transition: Option<svarog_timeline::Transition>,
    pub(super) item: Item,
}

/// La piste `track`, ses items en séquence jusqu'à `end`.
///
/// # Errors
///
/// [`Error::OtioTime`] si un instant ne se traduit pas ;
/// [`Error::OtioMisplaced`] si deux items partagent un instant ou si l'un
/// commence avant zéro ; [`Error::OtioRelativeMedia`] si un média n'a pas
/// de chemin absolu, [`Error::OtioMediaPath`] si ce chemin n'est pas de
/// l'UTF-8 valide.
pub(super) fn export(
    track: &svarog_timeline::Track,
    end: Timecode,
    ctx: &Context<'_>,
) -> Result<Track, Error> {
    Ok(Track {
        schema: "Track.1",
        metadata: metadata(TrackMeta::of(track))?,
        name: track.name.clone(),
        source_range: None,
        effects: Vec::new(),
        markers: Vec::new(),
        enabled: !track.muted,
        children: sequence(items(track, end, ctx)?, track.id(), end, ctx)?,
        kind: match track.kind() {
            TrackKind::Audio => "Audio",
            TrackKind::Video | TrackKind::Subtitle | TrackKind::Text => "Video",
        },
    })
}

/// Les clips de `[0, end)` et les calques de la piste, chacun à sa place.
/// Un clip entièrement avant zéro n'est pas écrit : une piste OTIO
/// commence à zéro, et la timeline ne joue pas ce qui la précède. Aucune
/// violation ne le nomme — `validate` juge les sources, pas les
/// positions — ; un clip à cheval sur zéro est refusé par
/// [`Error::OtioMisplaced`].
fn items(
    track: &svarog_timeline::Track,
    end: Timecode,
    ctx: &Context<'_>,
) -> Result<Vec<Placed>, Error> {
    let time = |source| Error::OtioTime { source };
    let mut placed = Vec::new();
    let zero = Timecode::new(0, 1).map_err(time)?;
    if zero < end {
        let whole = svarog_timeline::TimeRange::new(zero, end).map_err(time)?;
        for clip in track.clips_in(whole) {
            let range = clip.timeline_range().map_err(time)?;
            placed.push(Placed {
                range,
                transition: track.transition_at(range.start()).cloned(),
                item: media_clip(clip, ctx)?,
            });
        }
    }
    for layer in track.layers() {
        placed.push(text::clip(layer, ctx)?);
    }
    Ok(placed)
}

/// Le clip `clip` : la plage de son média, telle quelle, et sa vitesse en
/// effet quand elle n'est pas la normale.
///
/// `source_range` est en temps média, pas en temps de piste : c'est ce
/// qu'un lecteur ouvre, et ce qu'`otiotool --verify-ranges` juge contre
/// l'intervalle du média — écrire la durée occupée sur la piste rend
/// « SOURCE MEDIA OUT OF BOUNDS » dès qu'une vitesse s'en mêle. À vitesse
/// autre que la normale, la longueur qu'OTIO calcule pour la piste n'est
/// donc plus celle de la timeline. Le `LinearTimeWarp` la porte pour qui
/// la lit, et `metadata.svarog.speed` garde la fraction exacte.
fn media_clip(clip: &svarog_timeline::Clip, ctx: &Context<'_>) -> Result<Item, Error> {
    if let Some(nested) = ctx.media.nested(clip.media) {
        return Ok(Item::Stack(Box::new(nest::stack(clip, nested, ctx)?)));
    }
    let time = |source| Error::OtioTime { source };
    let (name, media_reference) = reference(clip.media, ctx)?;
    let effects = if clip.speed == Ratio::default() {
        Vec::new()
    } else {
        vec![LinearTimeWarp::new(scalar(clip.speed))]
    };
    Ok(Item::Clip(Box::new(Clip {
        schema: Clip::SCHEMA,
        metadata: metadata(ClipMeta::of(clip))?,
        name,
        source_range: TimeRange::exact(clip.source, ctx.grid).map_err(time)?,
        effects,
        markers: Vec::new(),
        enabled: clip.enabled,
        media_reference,
    })))
}

/// La vitesse en `f64`, ce que `time_scalar` est : le seul flottant de
/// l'export, à la frontière d'un format qui n'en connaît pas d'autre.
#[allow(clippy::cast_precision_loss)]
fn scalar(speed: Ratio) -> f64 {
    speed.num() as f64 / f64::from(speed.den().get())
}

/// Le nom du clip et ce qu'il joue : le fichier de l'index par son URL,
/// ou rien si l'index ne connaît pas le média.
fn reference(media: MediaId, ctx: &Context<'_>) -> Result<(String, MediaReference), Error> {
    let Some(entry) = ctx.media.entry(media) else {
        let missing = MediaReference::Missing {
            schema: MediaReference::MISSING,
            metadata: Value::Object(serde_json::Map::new()),
            name: "",
            available_range: None,
        };
        // Le nom que les lecteurs affichent : l'identifiant en décimal,
        // et non le `Debug` du type, qui n'est pas un format stable.
        // Sérialiser un entier n'échoue pas ; s'il le faisait, le clip
        // porterait un nom vide.
        let name = serde_json::to_value(media)
            .map(|id| format!("média {id}"))
            .unwrap_or_default();
        return Ok((name, missing));
    };
    let path =
        url::absolute(&entry.path, ctx.project_dir).ok_or_else(|| Error::OtioRelativeMedia {
            id: media,
            path: entry.path.clone(),
        })?;
    let target_url = url::file_url(&path).ok_or_else(|| Error::OtioMediaPath {
        id: media,
        path: path.clone(),
    })?;
    let name = path
        .file_stem()
        .map(|stem| stem.to_string_lossy().into_owned())
        .unwrap_or_default();
    let available = TimeRange::from_zero(entry.info.duration, ctx.grid)
        .map_err(|source| Error::OtioTime { source })?;
    let external = MediaReference::External {
        schema: MediaReference::EXTERNAL,
        metadata: Value::Object(serde_json::Map::new()),
        name: name.clone(),
        available_range: Some(available),
        target_url,
    };
    Ok((name, external))
}

/// La transition `transition` posée sur la coupe `at`, à cheval sur elle.
/// Le fondu enchaîné est le `SMPTE_Dissolve` d'OTIO ; un passage par le
/// noir ou le blanc n'y a pas de nom. De combien elle mord de chaque côté
/// se **lit** ([`svarog_timeline::Transition::footprint`]) : recalculer
/// `D/2` ici réécrirait dans un adaptateur une règle du domaine. Le
/// rendu, lui, **cale** cette emprise sur la trame depuis SV-284 et
/// diverge donc d'ici — ce qui s'exporte est l'intention du monteur, non
/// ce que Svarog rend. **SV-296** tranche ; `otio/tests/track.rs` chiffre
/// l'écart.
fn transition(
    transition: svarog_timeline::Transition,
    at: Timecode,
    ctx: &Context<'_>,
) -> Result<Item, Error> {
    let time = |source| Error::OtioTime { source };
    let reach = transition.footprint(at).map_err(time)?;
    let before = at.checked_sub(reach.start()).map_err(time)?;
    let after = reach.end().checked_sub(at).map_err(time)?;
    let in_offset = RationalTime::exact(before, ctx.grid).map_err(time)?;
    let out_offset = RationalTime::exact(after, ctx.grid).map_err(time)?;
    let kind = match transition.kind {
        TransitionKind::CrossFade => "SMPTE_Dissolve",
        // OTIO ne nomme que le fondu enchaîné : toute autre forme part
        // sous le nom générique, et sa métadonnée la dit (SV-444) ; celle
        // d'une extension, sa référence (SV-552).
        _ => "Custom_Transition",
    };
    Ok(Item::Transition(Transition {
        schema: Transition::SCHEMA,
        metadata: metadata(TransitionMeta {
            kind: transition.kind,
        })?,
        name: "",
        kind,
        in_offset,
        out_offset,
    }))
}

/// Les enfants de la piste : `placed` par début croissant, un `Gap`
/// devant ce qui ne suit pas le précédent, la transition d'une coupe
/// devant le clip qui y commence, un `Gap` final jusqu'à `end`.
fn sequence(
    mut placed: Vec<Placed>,
    track: TrackId,
    end: Timecode,
    ctx: &Context<'_>,
) -> Result<Vec<Item>, Error> {
    let time = |source| Error::OtioTime { source };
    placed.sort_by_key(|item| item.range.start());
    let mut children = Vec::with_capacity(placed.len());
    let mut cursor = Timecode::new(0, 1).map_err(time)?;
    for item in placed {
        let start = item.range.start();
        if start < cursor {
            return Err(Error::OtioMisplaced { track, at: start });
        }
        if cursor < start {
            children.push(gap(cursor, start, ctx)?);
        }
        if let Some(fade) = item.transition {
            children.push(transition(fade, start, ctx)?);
        }
        children.push(item.item);
        cursor = item.range.end();
    }
    if cursor < end {
        children.push(gap(cursor, end, ctx)?);
    }
    Ok(children)
}

/// `[from, to)` sans rien, `from < to`.
fn gap(from: Timecode, to: Timecode, ctx: &Context<'_>) -> Result<Item, Error> {
    let time = |source| Error::OtioTime { source };
    let duration = to.checked_sub(from).map_err(time)?;
    let range = svarog_timeline::TimeRange::new(from, duration).map_err(time)?;
    let written = TimeRange::exact(range, ctx.grid).map_err(time)?;
    Ok(Item::Gap(Gap::over(written)))
}
