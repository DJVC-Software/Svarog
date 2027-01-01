//! `set_clip { transform: { follow } }` (SV-487) : le recadrage qui suit
//! un sujet, résolu avant la commande.
//!
//! **Avant la commande, pas dedans**, comme `pulse.at: "bars"`
//! (`bars.rs`) : le fichier de suivi passe la porte des racines puis se
//! lit, l'image du média se lit dans l'index, les répliques dans les
//! sous-titres — rien de cela n'est dans l'éditeur que la commande prête.
//! Le suivi devient les images clés de `x`, `y` et `scale`, écrites en un
//! pas comme toute transformation. Dans un lot, le clip est lu tel qu'il
//! est avant le lot.
//!
//! **La réponse dit ce qui a été posé** sous `followed`, un objet par
//! clip suivi : l'échelle, le nombre d'images clés de chaque membre, et
//! les intervalles où le centre du sujet sort de la zone parce que la
//! garder montrerait un bord noir (`outside_zone`, vide d'ordinaire).

use serde_json::{Value, json};
use svarog_media::Stream;
use svarog_project::ProjectService;
use svarog_timeline::{Clip, Error, FrameRate, MediaId, Timecode};

use crate::error::adapter::{INVALID_PARAMS, NO_TRACKED_SUBJECT, UNKNOWN_SUBTITLES};
use crate::error::{ToolError, text, tool_error};
use crate::roots::Roots;
use crate::tools::timeline::checks::track;
use crate::tools::{paths, time};

use super::params::{ClipSetting, Edit, Op, PunchIn, Ranked};

mod geometry;
mod keys;
mod path;
mod plan;
mod punch;
mod smooth;

use self::plan::{Framing, Shot};

/// Le paramètre qui porte le fichier.
const PARAMETER: &str = "transform.follow.track_file";

/// `edit`, chaque suivi résolu en images clés, et ce qui a été posé.
///
/// # Errors
///
/// `path_outside_roots` avant toute lecture ; `invalid_track_file`,
/// `track_out_of_bounds` ; `unknown_clip` ; `no_tracked_subject` ;
/// `unknown_subtitles` pour un punch-in sans sous-titres ;
/// `invalid_params` pour un clip sans image, un autre média, une
/// réplique absente ou hors du clip.
pub(super) fn resolved(
    service: &ProjectService,
    edit: Edit,
    roots: &Roots,
) -> Result<(Edit, Vec<Value>), ToolError> {
    match edit {
        Edit::One(op) => {
            let (op, report) = followed(service, op, roots)?;
            Ok((Edit::One(op), report.into_iter().collect()))
        }
        Edit::Batch(ops) => {
            let mut reports = Vec::new();
            let mut played = Vec::with_capacity(ops.len());
            for ranked in ops {
                let (op, report) = followed(service, ranked.op, roots)?;
                reports.extend(report);
                played.push(Ranked { op, ..ranked });
            }
            Ok((Edit::Batch(played), reports))
        }
    }
}

/// `op`, son suivi résolu s'il en porte un.
fn followed(
    service: &ProjectService,
    op: Op,
    roots: &Roots,
) -> Result<(Op, Option<Value>), ToolError> {
    let Op::SetClip(id, ClipSetting::Follow(asked)) = op else {
        return Ok((op, None));
    };
    let (changes, follow) = *asked;
    let path = paths::checked(&follow.track_file, roots, PARAMETER)?;
    let timeline = service.editor()?.timeline();
    let clip = timeline.clip(id).map(|(_, clip)| clip.clone());
    let clip = clip.ok_or(Error::UnknownClip { clip: id })?;
    if follow.media.is_some_and(|media| media != clip.media) {
        let message = "le clip ne montre pas ce média : omets media_id pour le sien";
        return Err(refused("transform.follow.media_id", message));
    }
    let media = picture(service, clip.media)?;
    let centers = track::centers(path.as_path(), PARAMETER)?;
    let cue = follow
        .punch_in
        .as_ref()
        .map(|punch| window(service, &clip, punch))
        .transpose()?;
    let settings = timeline.settings();
    let shot = Shot {
        clip: &clip,
        frame: settings.resolution(),
        rate: settings.frame_rate(),
        media,
    };
    let framing = plan::plan(&shot, &follow, &centers, cue)?;
    let report = report(&clip, &framing, settings.frame_rate())?;
    let changes = changes.followed((framing.x, framing.y), framing.scale);
    Ok((
        Op::SetClip(id, ClipSetting::Transform(Box::new(changes))),
        Some(report),
    ))
}

/// La taille de l'image du média `media`.
fn picture(service: &ProjectService, media: MediaId) -> Result<(u32, u32), ToolError> {
    let entry = service.media().index().entry(media);
    let size = entry.and_then(|entry| {
        entry.info.streams.iter().find_map(|stream| match stream {
            Stream::Video { width, height, .. } => Some((*width, *height)),
            Stream::Audio { .. } | Stream::Subtitle { .. } => None,
        })
    });
    size.ok_or_else(|| refused("transform.follow", "le clip ne montre aucune image"))
}

/// La réplique du punch-in, en temps du clip, ramenée dans le clip.
fn window(
    service: &ProjectService,
    clip: &Clip,
    punch: &PunchIn,
) -> Result<(Timecode, Timecode), ToolError> {
    let language = match &punch.language {
        Some(language) => Some(language.clone()),
        None => service
            .subtitle_languages()?
            .first()
            .map(|tag| (*tag).clone()),
    };
    let no_subtitles = || tool_error(UNKNOWN_SUBTITLES, "le projet n'a pas ces sous-titres");
    let language = language.ok_or_else(no_subtitles)?;
    let srt = service.subtitle_srt(&language)?.ok_or_else(no_subtitles)?;
    let cues = svarog_render::srt_cues(&srt).map_err(ToolError::from)?;
    let parameter = "transform.follow.punch_in.cue";
    let cue = cues.get(punch.cue).ok_or_else(|| {
        refused(
            parameter,
            &format!("les sous-titres ont {} répliques", cues.len()),
        )
    })?;
    let shown = clip.timeline_range()?;
    let start = cue.span.start().max(shown.start());
    let end = cue.span.end().min(shown.end());
    if end <= start {
        return Err(refused(
            parameter,
            "la réplique ne passe pas pendant le clip",
        ));
    }
    Ok((
        start.checked_sub(clip.position)?,
        end.checked_sub(clip.position)?,
    ))
}

/// Ce qui a été posé sur `clip`.
fn report(clip: &Clip, framing: &Framing, rate: FrameRate) -> Result<Value, ToolError> {
    let frame = Timecode::from_frames(1, rate)?;
    let mut outside = Vec::new();
    let mut runs = framing.outside.iter().peekable();
    while let Some(first) = runs.next() {
        let mut last = *first;
        while runs.peek().is_some_and(|next| **next == last + 1) {
            last += 1;
            runs.next();
        }
        let start = clip.position.checked_add(framing.offsets[*first])?;
        let end = clip
            .position
            .checked_add(framing.offsets[last])?
            .checked_add(frame)?;
        outside.push(json!({ "start": time::compact(start), "end": time::compact(end) }));
    }
    let scale = framing
        .scale
        .keys()
        .iter()
        .map(|key| key.value.value())
        .max();
    Ok(json!({
        "clip_id": text(clip.id),
        "scale": scale.or_else(|| framing.scale.fixed().map(svarog_timeline::Level::value)),
        "keys": {
            "x": framing.x.keys().len(),
            "y": framing.y.keys().len(),
            "scale": framing.scale.keys().len(),
        },
        "outside_zone": outside,
    }))
}

/// Aucun sujet `id` sur ce que le clip joue.
fn untracked(id: Option<&str>) -> ToolError {
    tool_error(
        NO_TRACKED_SUBJECT,
        "aucune image que le clip montre n'a ce sujet dans le fichier de suivi",
    )
    .with_details(json!({ "parameter": PARAMETER, "id": id }))
}

/// Le refus du membre `parameter`.
fn refused(parameter: &'static str, message: &str) -> ToolError {
    tool_error(INVALID_PARAMS, format!("{parameter} : {message}"))
        .with_details(json!({ "parameter": parameter }))
}
