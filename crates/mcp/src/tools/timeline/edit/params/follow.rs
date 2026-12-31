//! `transform.follow` de `set_clip` (SV-487) : un recadrage qui suit un
//! sujet, lu dans le fichier de suivi de SV-486.
//!
//! **Un membre de `transform`, pas un outil** (ADR 0007, catalogue figé) :
//! suivre un sujet, c'est écrire les images clés de `x`, `y` et `scale`,
//! ce que `transform` écrit déjà. L'appel les calcule à la place de
//! l'agent ; nommer en plus `x`, `y` ou `scale` se contredirait, et est
//! refusé en `exclusive_params`.
//!
//! Ce module ne juge que la forme : le fichier, le clip et ses répliques
//! se lisent avant la commande (`edit/follow.rs`).

use rmcp::schemars;
use serde::Deserialize;
use serde_json::json;
use svarog_project::LanguageTag;
use svarog_timeline::{MediaId, Timecode};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, tool_error};
use crate::tools::paths::ToolPath;
use crate::tools::{ids, language, time};

/// Le lissage quand l'appel ne le dit pas : un tiers de seconde d'écart
/// type, qui efface le tremblement d'un suivi sans traîner derrière.
const SMOOTHING: (i64, u32) = (1, 3);

/// La durée d'une entrée ou d'une sortie de punch-in par défaut.
const EASE: (i64, u32) = (1, 4);

/// Le zoom d'un punch-in par défaut, en centièmes du cadrage suivi.
const PUNCH_ZOOM: u16 = 130;

/// Le recadrage qui suit un sujet.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct FollowParams {
    /// Le fichier de suivi de `avoid.track_file` (SV-486), `{fps, frames:
    /// [{f, boxes: [{id, x, y, w, h}]}]}` en % de l'image : absolu, sous
    /// une racine autorisée, relu à chaque appel.
    track_file: ToolPath,
    /// Le média dont `f` compte les images ; celui du clip par défaut, et
    /// refusé s'il n'est pas le sien.
    #[serde(default)]
    media_id: Option<String>,
    /// Le sujet suivi, par l'`id` de sa boîte ; la première boîte de
    /// chaque image par défaut.
    #[serde(default)]
    id: Option<String>,
    /// Où garder le centre du sujet, en % du cadre depuis le coin haut
    /// gauche ; le carré de 10 % au centre du cadre par défaut.
    #[serde(default)]
    zone: Option<ZoneParams>,
    /// L'agrandissement, en centièmes de l'échelle qui couvre tout le
    /// cadre : `100` par défaut, sans bord noir ; plus grand, l'image a de
    /// la place pour suivre un sujet dans les deux sens.
    #[serde(default)]
    #[schemars(range(min = 100, max = 400))]
    zoom: Option<u16>,
    /// L'écart type du lissage gaussien, en temps : `"1/3"` par défaut,
    /// `"0"` pour suivre image par image. Au plus 5 s.
    #[serde(default)]
    smoothing: Option<String>,
    /// Un zoom vers le sujet le temps d'une réplique des sous-titres.
    #[serde(default)]
    punch_in: Option<PunchInParams>,
}

/// La zone du cadre où garder le centre du sujet, en %.
#[derive(Debug, Clone, Copy, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct ZoneParams {
    /// Le bord gauche.
    #[schemars(range(max = 100))]
    x: u8,
    /// Le bord haut.
    #[schemars(range(max = 100))]
    y: u8,
    /// La largeur, au moins 1.
    #[schemars(range(min = 1, max = 100))]
    w: u8,
    /// La hauteur, au moins 1.
    #[schemars(range(min = 1, max = 100))]
    h: u8,
}

/// Un zoom vers le sujet le temps d'une réplique.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PunchInParams {
    /// Le numéro de la réplique, compté depuis 1 comme dans le `SubRip`.
    #[schemars(range(min = 1))]
    cue: u32,
    /// L'agrandissement pendant la réplique, en centièmes du cadrage
    /// suivi ; 130 par défaut.
    #[serde(default)]
    #[schemars(range(min = 101, max = 400))]
    zoom: Option<u16>,
    /// La durée de l'entrée et celle de la sortie, adoucies, en temps :
    /// `"1/4"` par défaut, ramenée à la moitié de la réplique au plus.
    #[serde(default)]
    ease: Option<String>,
    /// La langue des sous-titres ; la première du projet par défaut.
    #[serde(default)]
    language: Option<String>,
}

/// Le zoom d'un punch-in, jugé.
#[derive(Debug, Clone)]
pub(in crate::tools::timeline::edit) struct PunchIn {
    /// Le rang de la réplique, depuis 0.
    pub(in crate::tools::timeline::edit) cue: usize,
    /// L'agrandissement, en centièmes du cadrage suivi.
    pub(in crate::tools::timeline::edit) zoom: u16,
    /// L'entrée et la sortie.
    pub(in crate::tools::timeline::edit) ease: Timecode,
    /// La langue nommée, s'il y en a une.
    pub(in crate::tools::timeline::edit) language: Option<LanguageTag>,
}

/// Le suivi qu'un appel demande, jugé dans sa forme.
#[derive(Debug, Clone)]
pub(in crate::tools::timeline::edit) struct Follow {
    /// Le fichier de suivi, à juger contre les racines.
    pub(in crate::tools::timeline::edit) track_file: ToolPath,
    /// Le média nommé, s'il l'est.
    pub(in crate::tools::timeline::edit) media: Option<MediaId>,
    /// Le sujet nommé, s'il l'est.
    pub(in crate::tools::timeline::edit) id: Option<String>,
    /// La zone, en fractions du cadre : gauche, haut, droite, bas.
    pub(in crate::tools::timeline::edit) zone: [f64; 4],
    /// L'agrandissement, en centièmes de l'échelle qui couvre.
    pub(in crate::tools::timeline::edit) zoom: u16,
    /// L'écart type du lissage.
    pub(in crate::tools::timeline::edit) smoothing: Timecode,
    /// Le punch-in, s'il y en a un.
    pub(in crate::tools::timeline::edit) punch_in: Option<PunchIn>,
}

impl FollowParams {
    /// Le suivi, chaque champ jugé.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur `media_id` ; `invalid_time` sur un temps mal
    /// écrit ; `invalid_language` ; `invalid_params` sur une zone qui sort
    /// du cadre, un zoom hors bornes ou un lissage de plus de 5 s.
    pub(in crate::tools::timeline::edit) fn follow(self) -> Result<Follow, ToolError> {
        let media = self.media_id.as_deref();
        let media = media
            .map(|id| ids::read(id, "transform.follow.media_id"))
            .transpose()?;
        let zone = self.zone.map_or(Ok([0.45, 0.45, 0.55, 0.55]), zone)?;
        let zoom = bounded(self.zoom.unwrap_or(100), 100, "transform.follow.zoom")?;
        let smoothing = timed(self.smoothing, SMOOTHING, "transform.follow.smoothing")?;
        if smoothing > Timecode::new(5, 1).map_err(ToolError::from)? {
            return Err(refused("transform.follow.smoothing", "au plus 5 s"));
        }
        let punch_in = self.punch_in.map(PunchInParams::punch).transpose()?;
        Ok(Follow {
            track_file: self.track_file,
            media,
            id: self.id,
            zone,
            zoom,
            smoothing,
            punch_in,
        })
    }
}

impl PunchInParams {
    /// Le punch-in, chaque champ jugé.
    fn punch(self) -> Result<PunchIn, ToolError> {
        let parameter = "transform.follow.punch_in.cue";
        let cue = usize::try_from(
            self.cue
                .checked_sub(1)
                .ok_or_else(|| refused(parameter, "les répliques se comptent depuis 1"))?,
        )
        .map_err(|_| refused(parameter, "réplique hors d'atteinte"))?;
        let zoom = self.zoom.unwrap_or(PUNCH_ZOOM);
        let zoom = bounded(zoom, 101, "transform.follow.punch_in.zoom")?;
        let ease = timed(self.ease, EASE, "transform.follow.punch_in.ease")?;
        let language = self.language.as_deref();
        let language = language
            .map(|text| language::read(text, "transform.follow.punch_in.language"))
            .transpose()?;
        Ok(PunchIn {
            cue,
            zoom,
            ease,
            language,
        })
    }
}

/// La zone écrite, en fractions du cadre.
fn zone(written: ZoneParams) -> Result<[f64; 4], ToolError> {
    let ZoneParams { x, y, w, h } = written;
    let inside = w >= 1 && h >= 1 && u16::from(x) + u16::from(w) <= 100;
    if !inside || u16::from(y) + u16::from(h) > 100 {
        return Err(refused(
            "transform.follow.zone",
            "une zone d'au moins 1 % de côté, dans le cadre (0 à 100 %)",
        ));
    }
    let fraction = |value: u8| f64::from(value) / 100.0;
    Ok([fraction(x), fraction(y), fraction(x + w), fraction(y + h)])
}

/// `value`, de `min` à 400 centièmes.
fn bounded(value: u16, min: u16, parameter: &'static str) -> Result<u16, ToolError> {
    if (min..=400).contains(&value) {
        return Ok(value);
    }
    Err(refused(parameter, &format!("de {min} à 400 centièmes")))
}

/// Le temps écrit, ou `fallback` ; jamais négatif.
fn timed(
    written: Option<String>,
    (num, den): (i64, u32),
    parameter: &'static str,
) -> Result<Timecode, ToolError> {
    let value = match written {
        Some(text) => time::read(&text, parameter)?,
        None => Timecode::new(num, den).map_err(ToolError::from)?,
    };
    if value < Timecode::ZERO {
        return Err(refused(parameter, "une durée positive ou nulle"));
    }
    Ok(value)
}

/// Le refus du membre `parameter`.
fn refused(parameter: &'static str, message: &str) -> ToolError {
    tool_error(INVALID_PARAMS, format!("{parameter} : {message}"))
        .with_details(json!({ "parameter": parameter }))
}
