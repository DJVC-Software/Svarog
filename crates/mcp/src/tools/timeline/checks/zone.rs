//! Les zones à éviter et la zone sûre à la frontière (SV-477, SV-478) :
//! `avoid` lu, la bande des sous-titres incrustés relue du projet, les
//! places conseillées écrites sous `suggested`, et `fix` qui les pose.
//!
//! **`fix` passe par les écritures ordinaires** : un titre se déplace par
//! l'éditeur, une écriture que `timeline_history` défait ; les
//! sous-titres se rattachent avec leur marge neuve, comme `subtitles_set`
//! les attacherait.

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_project::{LanguageTag, ProjectService, SubtitleMode, SubtitleTrack};
use svarog_timeline::{Area, Avoid, MediaId, Ratio, Spot, SubtitleBand};

use crate::error::{ToolError, text};
use crate::tools::ids;
use crate::tools::paths::ToolPath;

/// Une zone qu'aucun texte ne doit couvrir : un rectangle, ou le cadre
/// d'un sujet qui bouge, lu dans un fichier de suivi (SV-486).
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(untagged)]
pub(in crate::tools::timeline) enum AvoidParams {
    /// Le cadre d'un sujet qui bouge, image par image.
    Track(TrackParams),
    /// Un rectangle fixe.
    Zone(ZoneParams),
}

/// Un rectangle fixe, en pour cent de l'image.
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline) struct ZoneParams {
    /// Bord gauche, de 0 à 100.
    #[schemars(range(min = 0, max = 100))]
    x: u8,
    /// Bord haut, de 0 à 100.
    #[schemars(range(min = 0, max = 100))]
    y: u8,
    /// Largeur, de 0 à 100.
    #[schemars(range(min = 0, max = 100))]
    w: u8,
    /// Hauteur, de 0 à 100.
    #[schemars(range(min = 0, max = 100))]
    h: u8,
    /// Le plan pendant lequel elle compte, forme décimale de son
    /// identifiant ; toute la vidéo sans lui.
    #[serde(default)]
    clip_id: Option<String>,
}

/// Un fichier de suivi (`docs/mcp/montage.md`).
#[derive(Debug, Clone, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline) struct TrackParams {
    /// Le fichier JSON que Blender écrit, `{ fps, frames: [{ f, boxes:
    /// [{ id, x, y, w, h }] }] }`, en pour cent de l'image : absolu, sous
    /// une racine autorisée ; relu à chaque appel.
    track_file: ToolPath,
    /// Le média dont `f` compte les images : chaque clip qui le montre
    /// reprend les siennes (rognage, vitesse, sens). Sans lui, l'image 0
    /// est le début de la timeline.
    #[serde(default)]
    media_id: Option<String>,
}

/// Une zone jugée, avant le projet : fixe, ou un fichier de suivi pas
/// encore lu.
pub(in crate::tools::timeline) enum Zone {
    /// Un rectangle.
    Fixed(Avoid),
    /// Un suivi : son chemin, et le média dont il compte les images.
    Track(ToolPath, Option<MediaId>),
}

/// Ce qu'évitent les textes, et s'il faut les y déplacer.
pub(in crate::tools::timeline) struct Guard {
    /// Les zones à éviter.
    pub(in crate::tools::timeline) zones: Vec<Zone>,
    /// Vrai : les textes sont déplacés hors d'elles.
    pub(in crate::tools::timeline) fix: bool,
}

impl AvoidParams {
    /// La zone jugée.
    ///
    /// # Errors
    ///
    /// `invalid_id` si `clip_id` ou `media_id` n'est pas la forme décimale
    /// d'un `u64`.
    pub(in crate::tools::timeline) fn zone(&self) -> Result<Zone, ToolError> {
        let zone = match self {
            Self::Track(track) => {
                let media = track.media_id.as_deref();
                let media = media
                    .map(|id| ids::read(id, "avoid.media_id"))
                    .transpose()?;
                return Ok(Zone::Track(track.track_file.clone(), media));
            }
            Self::Zone(zone) => zone,
        };
        let clip = zone.clip_id.as_deref();
        let clip = clip.map(|id| ids::read(id, "avoid.clip_id")).transpose()?;
        let percent = |value: u8| i64::from(value.min(100));
        Ok(Zone::Fixed(Avoid {
            area: Area {
                x: percent(zone.x),
                y: percent(zone.y),
                w: percent(zone.w),
                h: percent(zone.h),
            },
            clip,
            during: None,
        }))
    }
}

/// Les sous-titres incrustés du projet : la première langue qui l'est, et
/// sa piste.
pub(super) fn burnt(
    service: &ProjectService,
) -> Result<Option<(LanguageTag, SubtitleTrack)>, ToolError> {
    for language in service.subtitle_languages()? {
        if let Some(track) = service.subtitles(language)?
            && matches!(track.mode, SubtitleMode::BurnIn { .. })
        {
            return Ok(Some((language.clone(), track.clone())));
        }
    }
    Ok(None)
}

/// La bande d'une piste incrustée.
pub(super) fn band(track: &SubtitleTrack) -> Option<SubtitleBand> {
    match &track.mode {
        SubtitleMode::BurnIn { style } => Some(SubtitleBand {
            size_px: style.size.get(),
            margin_px: style.margin,
        }),
        SubtitleMode::Sidecar => None,
    }
}

/// Une place conseillée dans la réponse.
pub(super) fn suggested(spot: &Spot) -> Value {
    let target = spot.layer.map_or_else(|| json!("subtitles"), text);
    json!({ "target": target, "x": spot.x, "y": spot.y })
}

/// Pose les places de `spots` : chaque titre à la sienne, les sous-titres
/// de `burnt` à leur marge neuve ; rend combien en ont bougé.
///
/// # Errors
///
/// Ce que l'éditeur refuse d'une position, ou le service de l'attache.
pub(super) fn fix(
    service: &mut ProjectService,
    spots: &[Spot],
    burnt: Option<&(LanguageTag, SubtitleTrack)>,
) -> Result<usize, ToolError> {
    let mut moved = 0;
    for spot in spots {
        let Some(id) = spot.layer else {
            if let Some((language, track)) = burnt {
                moved += usize::from(raise(service, (language, track), spot.y)?);
            }
            continue;
        };
        let (x, y) = (Ratio::new(spot.x, 100)?, Ratio::new(spot.y, 100)?);
        service.command(|editor| {
            let Some((_, layer)) = editor.timeline().layer(id) else {
                return Ok(());
            };
            let mut layer = layer.clone();
            layer.set_position(x, y)?;
            editor.update_layer(layer)
        })?;
        moved += 1;
    }
    Ok(moved)
}

/// Rattache les sous-titres de `language` le bas à `bottom` % de l'image.
fn raise(
    service: &mut ProjectService,
    (language, track): (&LanguageTag, &SubtitleTrack),
    bottom: i64,
) -> Result<bool, ToolError> {
    let SubtitleMode::BurnIn { style } = &track.mode else {
        return Ok(false);
    };
    let height = service.editor()?.timeline().settings().resolution().1;
    let below = u64::try_from(100 - bottom.clamp(0, 100)).unwrap_or(0);
    let margin = u32::try_from(below * u64::from(height) / 100).unwrap_or(style.margin);
    let Some(srt) = service.subtitle_srt(language)? else {
        return Ok(false);
    };
    let mut raised = style.clone();
    raised.margin = margin;
    let track = SubtitleTrack {
        mode: SubtitleMode::BurnIn { style: raised },
    };
    service.attach_subtitles(language.clone(), track, &srt)?;
    Ok(true)
}
