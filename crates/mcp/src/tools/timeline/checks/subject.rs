//! Un sujet qui bouge, sous `avoid: [{ track_file }]` (SV-486) : le
//! fichier jugé contre les racines puis lu, ses images posées sur la
//! timeline, et les répliques incrustées mesurées sur leur plan.
//!
//! **La place d'une réplique est celle du plan** que le rendu et la
//! fenêtre dessinent (SV-479) : ses lignes, leur hauteur de ligne, leur
//! largeur à la police mesurée, et le bord du texte autour. Sans police
//! mesurée, la ligne prend les 80 % du milieu de l'image.
//!
//! **`fix` écrit une hauteur par réplique déplacée** sous
//! `style.positions`, pour toute sa durée : la fenêtre et le rendu la
//! lisent du même style. Une réplique qu'aucune place des zones sûres ne
//! dégage garde la moins couvrante, et `warnings` la nomme.

use serde_json::{Value, json};
use svarog_project::{LanguageTag, ProjectService, SubtitleMode, SubtitleStyle, SubtitleTrack};
use svarog_render::{FontIndex, caption_plan};
use svarog_timeline::{
    Alert, Avoid, Bottom, Caption, CaptionHeight, MediaId, Network, TimeRange, Timeline,
    caption_alerts, lift,
};

use crate::error::ToolError;
use crate::roots::Roots;
use crate::tools::paths;
use crate::tools::render::subtitles::ass;
use crate::tools::time;

use super::follow;
use super::track::{self, Track};
use super::zone::{self, Zone};

mod block;

/// Une zone dont le fichier est lu.
pub(super) enum Resolved {
    /// Un rectangle.
    Fixed(Avoid),
    /// Un suivi, et le média dont il compte les images.
    Read(Track, Option<MediaId>),
}

/// Les zones de `zones`, chaque fichier de suivi jugé contre `roots` avant
/// qu'aucun ne soit lu.
///
/// # Errors
///
/// `path_outside_roots` ; ceux de la lecture du suivi.
pub(super) fn resolve(zones: Vec<Zone>, roots: &Roots) -> Result<Vec<Resolved>, ToolError> {
    let mut checked = Vec::with_capacity(zones.len());
    for zone in zones {
        checked.push(match zone {
            Zone::Fixed(avoid) => Ok(avoid),
            Zone::Track(path, media) => {
                Err((paths::checked(&path, roots, "avoid.track_file")?, media))
            }
        });
    }
    checked
        .into_iter()
        .map(|zone| match zone {
            Ok(avoid) => Ok(Resolved::Fixed(avoid)),
            Err((path, media)) => Ok(Resolved::Read(track::read(path.as_path())?, media)),
        })
        .collect()
}

/// Vrai si l'une des zones est un suivi.
pub(super) fn tracked(zones: &[Resolved]) -> bool {
    zones.iter().any(|zone| matches!(zone, Resolved::Read(..)))
}

/// Les zones de `zones` posées sur `timeline`.
pub(super) fn avoid(zones: &[Resolved], timeline: &Timeline) -> Vec<Avoid> {
    zones
        .iter()
        .flat_map(|zone| match zone {
            Resolved::Fixed(avoid) => vec![*avoid],
            Resolved::Read(track, media) => follow::zones(track, timeline, *media),
        })
        .collect()
}

/// Une alerte par réplique incrustée qui couvre un sujet qui bouge.
///
/// # Errors
///
/// Ceux du service qui relit les sous-titres.
pub(super) fn alerts(
    service: &ProjectService,
    timeline: &Timeline,
    avoid: &[Avoid],
    fonts: &FontIndex,
) -> Result<Vec<Alert>, ToolError> {
    let Some(burnt) = Burnt::read(service)? else {
        return Ok(Vec::new());
    };
    let captions = burnt.captions(fonts, &burnt.style.positions);
    Ok(caption_alerts(timeline, &captions, avoid))
}

/// Écarte chaque réplique incrustée des zones de `avoid`, dans les marges
/// de `network` : le nombre de répliques déplacées, et un avertissement
/// par réplique qu'aucune place ne dégage.
///
/// # Errors
///
/// Ceux du service qui relit et rattache les sous-titres.
pub(super) fn fix(
    service: &mut ProjectService,
    avoid: &[Avoid],
    network: Option<Network>,
    fonts: &FontIndex,
) -> Result<(usize, Vec<Value>), ToolError> {
    let Some(burnt) = Burnt::read(service)? else {
        return Ok((0, Vec::new()));
    };
    let captions = burnt.captions(fonts, &[]);
    let lifts = lift(service.editor()?.timeline(), &captions, avoid, network);
    // Le bas des lignes à la marge du style, au pour cent qui le contient :
    // la réplique levée le pose au plus haut de sa place.
    let (margin, tall) = (
        u64::from(burnt.style.margin),
        u64::from(burnt.frame.1.max(1)),
    );
    let base = i64::try_from(tall.saturating_sub(margin) * 100 / tall).unwrap_or(100);
    let mut positions = Vec::new();
    let mut warnings = Vec::new();
    for (caption, lifted) in captions.iter().zip(&lifts) {
        if !lifted.clear {
            warnings.push(uncleared(lifted.range));
        }
        let shift = lifted.bottom - (caption.block.y + caption.block.h);
        if shift != 0 {
            positions.extend(height(lifted.range, base + shift));
        }
    }
    let moved = positions.len();
    let mut style = burnt.style.clone();
    style.positions = positions;
    let track = SubtitleTrack {
        mode: SubtitleMode::BurnIn { style },
    };
    service.attach_subtitles(burnt.language, track, &burnt.srt)?;
    Ok((moved, warnings))
}

/// La hauteur qui pose le bas à `bottom` % sur `range`, gardé dans
/// l'image.
fn height(range: TimeRange, bottom: i64) -> Option<CaptionHeight> {
    let y = i32::try_from(bottom.clamp(0, 100)).ok()?;
    Some(CaptionHeight {
        from: range.start(),
        to: range.end(),
        y: Bottom::new(y).ok()?,
    })
}

/// L'avertissement d'une réplique qui couvre encore le sujet.
fn uncleared(range: TimeRange) -> Value {
    json!({
        "code": "subject_not_cleared",
        "message": "aucune place des zones sûres ne dégage le sujet : la réplique garde celle \
                    qui le couvre le moins",
        "start": time::compact(range.start()),
        "end": time::compact(range.end()),
    })
}

/// Les sous-titres incrustés du projet : leur langue, leur style, leur
/// texte, et l'image du projet.
struct Burnt {
    language: LanguageTag,
    style: SubtitleStyle,
    srt: String,
    frame: (u32, u32),
}

impl Burnt {
    /// Ceux de la première langue incrustée.
    fn read(service: &ProjectService) -> Result<Option<Self>, ToolError> {
        let Some((language, track)) = zone::burnt(service)? else {
            return Ok(None);
        };
        let SubtitleMode::BurnIn { style } = track.mode else {
            return Ok(None);
        };
        let Some(srt) = service.subtitle_srt(&language)? else {
            return Ok(None);
        };
        let frame = service.editor()?.timeline().settings().resolution();
        Ok(Some(Self {
            language,
            style,
            srt,
            frame,
        }))
    }

    /// Chaque réplique et la place que son plan lui donne sous `positions`,
    /// dans l'image du projet ; aucune si le texte ne se compose pas.
    fn captions(&self, fonts: &FontIndex, positions: &[CaptionHeight]) -> Vec<Caption> {
        let mut style = ass(&self.style);
        style.positions = positions.to_vec();
        let face = fonts.caption_face(&style.font, &self.srt);
        let cues = svarog_render::srt_cues(&self.srt).unwrap_or_default();
        let Ok(plan) = caption_plan(&self.srt, &style, self.frame, &face) else {
            return Vec::new();
        };
        cues.iter()
            .enumerate()
            .filter_map(|(rank, cue)| {
                Some(Caption {
                    range: cue.span,
                    block: block::block(&plan, rank, &face)?,
                })
            })
            .collect()
    }
}
