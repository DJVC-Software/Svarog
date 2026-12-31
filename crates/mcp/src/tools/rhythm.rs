//! L'aimant de la musique (SV-452) : `snap: "beat" | "bar" | "drop"` sur
//! une position de `timeline_edit` ou de `text_layer_edit` la pose sur le
//! repère le plus proche de la musique, avant la commande.
//!
//! **Avant la commande**, comme `pulse.at: "bars"` (`timeline/edit/bars.rs`)
//! : le rythme d'un média passe par l'analyse et son cache
//! (`media_analyze { op: "beats" }`), que le service tient à côté de
//! l'éditeur. Les repères sont lus sur la timeline d'avant l'appel ; une
//! musique posée plus tôt dans le même lot n'est pas encore là.
//!
//! **La musique du projet** : chaque clip actif des pistes guide (SV-485),
//! s'il y en a — le son tendance sur lequel le montage se cale, et qui ne
//! part pas au rendu —, sinon des pistes de musique — le rôle du contrôle
//! du mix (`Role::Music` : un ducking, ou un nom qui commence par
//! « musique » ou « music ») —, ou le seul clip `music_clip_id`. Le guide
//! passe d'office : on le pose pour s'y caler, et la musique du mix, s'il
//! y en a une, se vise encore par `music_clip_id`. Ses repères sont ceux de sa source, portés sur la piste
//! à sa place et à sa vitesse.
//!
//! **À une demi-période au plus.** Un temps tient une position à une
//! demi-période de temps ; une mesure, et un drop qui tombe sur une mesure,
//! à une demi-mesure, la mesure étant de quatre temps (`media/beats/meter.rs`).
//! Plus loin, rien ne bouge, et la réponse le dit. Le repère retenu passe
//! à la trame la plus proche : toute borne de clip est sur une trame.
//!
//! **`snap: "frame"`** n'aimante sur rien : il arrondit à la grille tous
//! les temps de la pose (SV-474, `rhythm/frame.rs`).

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Map, Value, json};
use svarog_media::Beats;
use svarog_project::ProjectService;
use svarog_timeline::{Clip, ClipId, Error, FrameRate, Ratio, Role, Timecode, Timeline, Track};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::{ids, time};

/// Les temps d'une mesure.
const BEATS_PER_BAR: i64 = 4;

/// Le repère où poser une position : un repère de la musique, ou la
/// trame (SV-474).
#[derive(
    Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, Deserialize, schemars::JsonSchema,
)]
#[serde(rename_all = "snake_case")]
pub(crate) enum SnapTo {
    /// Le temps le plus proche.
    Beat,
    /// Le début de mesure le plus proche.
    Bar,
    /// Le drop le plus proche.
    Drop,
    /// La trame la plus proche, pour chaque temps hors trame de
    /// l'opération, sans musique (SV-474).
    Frame,
}

impl SnapTo {
    /// Le nom de l'aimant, tel que `snap` l'écrit.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Beat => "beat",
            Self::Bar => "bar",
            Self::Drop => "drop",
            Self::Frame => "frame",
        }
    }
}

/// Un aimant demandé : le repère, et la musique qui le donne.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Snap {
    to: SnapTo,
    /// Le clip de musique nommé ; `None`, les pistes de musique.
    music: Option<ClipId>,
}

impl Snap {
    /// Vrai pour `frame` : l'arrondi à la grille, et non l'aimant de la
    /// musique.
    pub(crate) fn is_frame(&self) -> bool {
        self.to == SnapTo::Frame
    }

    /// L'aimant que `to` et `music` écrivent ; aucun sans `to`.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur `music_clip_id` ; `invalid_params` s'il est écrit
    /// sans `snap`.
    pub(crate) fn read(to: Option<SnapTo>, music: Option<&str>) -> Result<Option<Self>, ToolError> {
        let music = music.map(|id| ids::read(id, "music_clip_id")).transpose()?;
        match (to, music) {
            (Some(to), music) => Ok(Some(Self { to, music })),
            (None, None) => Ok(None),
            (None, Some(_)) => Err(tool_error(
                INVALID_PARAMS,
                "music_clip_id ne sert qu'avec snap",
            )
            .with_details(json!({ "parameter": "music_clip_id" }))),
        }
    }
}

/// Ce que l'aimant a fait d'une position.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Snapped {
    to: SnapTo,
    from: Timecode,
    at: Timecode,
    /// Le repère le plus proche et la portée, quand il était trop loin ;
    /// aucun repère du tout, `None` dedans.
    missed: Option<(Option<Timecode>, Timecode)>,
}

/// Un repère sur la piste, et la distance à laquelle il tient.
#[derive(Debug, Clone, Copy)]
struct Mark {
    at: Timecode,
    reach: Timecode,
}

impl Snapped {
    /// La position, aimantée ou telle quelle.
    pub(crate) const fn at(&self) -> Timecode {
        self.at
    }

    /// Ce que la réponse en dit : le repère, la position, et de combien
    /// elle a bougé, en secondes ; `missed` quand rien n'a bougé.
    pub(crate) fn report(&self) -> Value {
        let mut fields = Map::new();
        fields.insert("to".to_owned(), json!(self.to.name()));
        fields.insert("at".to_owned(), time::compact(self.at));
        let moved = self.at.checked_sub(self.from).unwrap_or(Timecode::ZERO);
        fields.insert("moved".to_owned(), time::compact(moved));
        if let Some((nearest, reach)) = self.missed {
            let reach = compact_text(reach);
            let why = nearest.map_or_else(
                || format!("aucun repère « {} » dans la musique", self.to.name()),
                |nearest| {
                    let nearest = compact_text(nearest);
                    format!("aucun repère à moins de {reach} s ; le plus proche est à {nearest} s")
                },
            );
            fields.insert("missed".to_owned(), json!(why));
        }
        Value::Object(fields)
    }
}

/// `raw` aimanté par `snap` sur la musique du projet de `service`.
///
/// # Errors
///
/// `unknown_clip` si `music_clip_id` n'est pas posé ; `invalid_params`
/// sans aucune musique ; ce que l'analyse refuse (`unsupported` pour un
/// média sans son).
pub(crate) fn snap(
    service: &mut ProjectService,
    snap: Snap,
    raw: Timecode,
) -> Result<Snapped, ToolError> {
    let timeline = service.editor().map_err(ToolError::from)?.timeline();
    let rate = timeline.settings().frame_rate();
    let clips = music(timeline, snap.music)?;
    let mut marks = Vec::new();
    for clip in &clips {
        let beats = service.media_beats(clip.media).map_err(ToolError::from)?;
        marks.extend(clip_marks(clip, &beats, snap.to).map_err(ToolError::from)?);
    }
    held(&marks, raw, rate)
        .map(|(at, missed)| Snapped {
            to: snap.to,
            from: raw,
            at,
            missed,
        })
        .map_err(ToolError::from)
}

/// Les clips de musique : `named`, ou ceux, actifs, des pistes guide, ou
/// à défaut des pistes de musique.
fn music(timeline: &Timeline, named: Option<ClipId>) -> Result<Vec<Clip>, ToolError> {
    if let Some(clip) = named {
        return timeline
            .clip(clip)
            .map(|(_, clip)| vec![clip.clone()])
            .ok_or_else(|| ToolError::from(Error::UnknownClip { clip }));
    }
    let played = |chosen: &dyn Fn(&Track) -> bool| -> Vec<Clip> {
        let tracks = timeline.tracks().iter().filter(|track| chosen(track));
        let clips = tracks.flat_map(|track| track.clips().values());
        clips.filter(|clip| clip.enabled).cloned().collect()
    };
    let mut clips = played(&|track| track.guide);
    if clips.is_empty() {
        clips = played(&|track| Role::of(timeline, track) == Some(Role::Music));
    }
    if clips.is_empty() {
        let message = "snap : aucune musique ; poser une piste guide, nommer une piste « Musique » ou donner music_clip_id";
        return Err(
            tool_error(INVALID_PARAMS, message).with_details(json!({ "parameter": "snap" }))
        );
    }
    Ok(clips)
}

/// Les repères `to` de `beats` que `clip` joue, sur la piste.
fn clip_marks(clip: &Clip, beats: &Beats, to: SnapTo) -> Result<Vec<Mark>, Error> {
    let Some(period) = beats.period else {
        return Ok(Vec::new());
    };
    let (instants, reach): (Vec<Timecode>, Timecode) = match to {
        SnapTo::Beat => (beats.beats.clone(), period.checked_div(Ratio::new(2, 1)?)?),
        SnapTo::Bar => (beats.bars.clone(), period.checked_mul(BEATS_PER_BAR / 2)?),
        SnapTo::Drop => (
            beats.surges.iter().map(|surge| surge.at).collect(),
            period.checked_mul(BEATS_PER_BAR / 2)?,
        ),
        // `frame` ne lit pas la musique : `Rounding` le prend avant.
        SnapTo::Frame => return Ok(Vec::new()),
    };
    let reach = reach.checked_div(clip.speed)?;
    Ok(instants
        .into_iter()
        .filter_map(|at| on_track(clip, at))
        .map(|at| Mark { at, reach })
        .collect())
}

/// L'instant `at` de la source de `clip`, sur la piste ; aucun s'il n'est
/// pas joué.
pub(crate) fn on_track(clip: &Clip, at: Timecode) -> Option<Timecode> {
    if !clip.source.contains(at) {
        return None;
    }
    let read = at.checked_sub(clip.source.start()).ok()?;
    let played = read.checked_div(clip.speed).ok()?;
    clip.position.checked_add(played).ok()
}

/// La position que `marks` font de `raw` : le plus proche, sur la trame
/// la plus proche à `rate`, s'il tient ; sinon `raw`, et ce qui a manqué,
/// le plus proche dit à la trame.
#[expect(clippy::type_complexity, reason = "une paire lue sur place")]
fn held(
    marks: &[Mark],
    raw: Timecode,
    rate: FrameRate,
) -> Result<(Timecode, Option<(Option<Timecode>, Timecode)>), Error> {
    let mut nearest: Option<(Timecode, Mark)> = None;
    for mark in marks {
        let gap = gap(raw, mark.at)?;
        if nearest.is_none_or(|(best, _)| gap < best) {
            nearest = Some((gap, *mark));
        }
    }
    match nearest {
        Some((gap, mark)) if gap <= mark.reach => Ok((nearest_frame(mark.at, rate)?, None)),
        Some((_, mark)) => {
            let nearest = nearest_frame(mark.at, rate)?;
            Ok((raw, Some((Some(nearest), mark.reach))))
        }
        None => Ok((raw, Some((None, Timecode::ZERO)))),
    }
}

/// L'écart entre deux instants, sans signe.
fn gap(one: Timecode, other: Timecode) -> Result<Timecode, Error> {
    if one <= other {
        other.checked_sub(one)
    } else {
        one.checked_sub(other)
    }
}

/// La trame la plus proche de `at` à `rate`, la suivante à égalité.
pub(crate) fn nearest_frame(at: Timecode, rate: FrameRate) -> Result<Timecode, Error> {
    let half = Timecode::from_frames(1, rate)?.checked_div(Ratio::new(2, 1)?)?;
    Timecode::from_frames(at.checked_add(half)?.frame_containing(rate)?, rate)
}

/// `time` en secondes décimales, pour une phrase.
fn compact_text(time: Timecode) -> String {
    let value = time::compact(time);
    value
        .as_str()
        .map_or_else(|| value.to_string(), str::to_owned)
}

mod frame;
#[cfg(test)]
mod tests;

pub(crate) use self::frame::Rounding;
