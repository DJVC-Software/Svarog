//! Un générateur tel que le manifeste de son extension le décrit
//! (SV-512, ADR 0021) : son nom, ses paramètres typés, sa sortie, et la
//! durée, la cadence et la taille qu'une recette prend sans les dire.
//!
//! La forme écrite ([`WrittenGenerator`]) se lit de n'importe quel format
//! que `serde` sait lire — la fenêtre la tire du TOML du manifeste, sans
//! que ce crate connaisse le TOML. Elle se juge ici, une fois : un
//! manifeste dont un générateur enfreint une règle est refusé en entier,
//! avec la phrase qui la nomme.

use serde::{Deserialize, Serialize};
use svarog_timeline::{FrameRate, Timecode};

use super::param::{Param, WrittenParam};

/// Le plus de paramètres qu'un générateur déclare.
const PARAMS_MAX: usize = 64;
/// La plus longue durée qu'une recette demande : dix minutes.
pub(super) const DURATION_MAX_SECONDS: i64 = 600;
/// Le plus grand côté d'une image générée.
const SIDE_MAX: u32 = 7_680;
/// Le plus petit côté d'une image générée.
const SIDE_MIN: u32 = 16;

/// Ce qu'un générateur produit.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
#[serde(rename_all = "snake_case")]
pub enum Output {
    /// Une vidéo opaque : un fichier, ou des images numérotées.
    Video,
    /// Une vidéo qui garde sa transparence : des PNG numérotés, ou un
    /// fichier qui la porte.
    VideoAlpha,
    /// Un son.
    Audio,
    /// Une image fixe.
    Image,
}

impl Output {
    /// Vrai si la sortie porte des images.
    #[must_use]
    pub const fn has_video(self) -> bool {
        !matches!(self, Self::Audio)
    }
}

/// Un générateur, jugé.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GeneratorSpec {
    /// Son identifiant dans l'extension : `[a-z0-9-]`, 1 à 40 caractères.
    pub id: String,
    /// Son nom montré.
    pub title: String,
    /// Ce qu'il fait ; vide sans description.
    pub description: String,
    /// Ce qu'il produit.
    pub output: Output,
    /// La durée d'une recette qui n'en dit pas.
    pub duration: Timecode,
    /// La cadence de ses images.
    pub frame_rate: FrameRate,
    /// La largeur de ses images, en pixels.
    pub width: u32,
    /// La hauteur de ses images, en pixels.
    pub height: u32,
    /// Ses paramètres, dans l'ordre du manifeste : celui de l'inspecteur.
    pub params: Vec<Param>,
}

/// Ce que le manifeste écrit d'un générateur, avant jugement.
#[derive(Debug, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct WrittenGenerator {
    id: String,
    title: String,
    #[serde(default)]
    description: String,
    output: Output,
    #[serde(default)]
    duration: Option<String>,
    #[serde(default)]
    frame_rate: Option<String>,
    #[serde(default)]
    width: Option<u32>,
    #[serde(default)]
    height: Option<u32>,
    #[serde(default)]
    param: Vec<WrittenParam>,
}

impl WrittenGenerator {
    /// Le générateur, jugé ; ou la phrase qui dit pourquoi il est refusé.
    ///
    /// # Errors
    ///
    /// La règle enfreinte, en clair, le générateur nommé.
    pub fn judged(self) -> Result<GeneratorSpec, String> {
        let id = self.id.clone();
        let named = |reason: String| format!("générateur « {id} » : {reason}");
        if !is_id(&self.id) {
            return Err(named(
                "id fait de a-z, 0-9 et -, de 1 à 40 caractères".into(),
            ));
        }
        if self.title.trim().is_empty() || self.title.chars().count() > 200 {
            return Err(named("title vide ou de plus de 200 caractères".into()));
        }
        let duration = match self.duration.as_deref() {
            Some(text) => duration(text).map_err(named)?,
            None => Timecode::new(5, 1).map_err(|error| named(error.to_string()))?,
        };
        let frame_rate = match self.frame_rate.as_deref() {
            Some(text) => frame_rate(text).map_err(named)?,
            None => FrameRate::FPS_30,
        };
        let (width, height) = (self.width.unwrap_or(1920), self.height.unwrap_or(1080));
        let side = SIDE_MIN..=SIDE_MAX;
        if !side.contains(&width) || !side.contains(&height) {
            return Err(named(format!("width et height de {SIDE_MIN} à {SIDE_MAX}")));
        }
        let params = params(self.param).map_err(named)?;
        Ok(GeneratorSpec {
            id: self.id,
            title: self.title,
            description: self.description,
            output: self.output,
            duration,
            frame_rate,
            width,
            height,
            params,
        })
    }
}

/// Les paramètres, jugés un à un, chacun sous un nom à lui.
fn params(written: Vec<WrittenParam>) -> Result<Vec<Param>, String> {
    if written.len() > PARAMS_MAX {
        return Err(format!("au plus {PARAMS_MAX} paramètres"));
    }
    let mut params: Vec<Param> = Vec::with_capacity(written.len());
    for param in written {
        let param = param.judged()?;
        if params.iter().any(|seen| seen.name == param.name) {
            return Err(format!("paramètre « {} » déclaré deux fois", param.name));
        }
        params.push(param);
    }
    Ok(params)
}

/// La durée écrite en secondes décimales (ADR 0020), de plus de zéro à
/// dix minutes.
///
/// # Errors
///
/// La phrase qui dit la forme et les bornes attendues.
pub(super) fn duration(text: &str) -> Result<Timecode, String> {
    let refused = || format!("durée « {text} » : de plus de 0 à {DURATION_MAX_SECONDS} secondes");
    let time = Timecode::from_decimal(text).map_err(|_| refused())?;
    let ceiling = Timecode::new(DURATION_MAX_SECONDS, 1).map_err(|_| refused())?;
    if time.num() <= 0 || time > ceiling {
        return Err(refused());
    }
    Ok(time)
}

/// La cadence écrite `30` ou `30000/1001`, de 1 à 120 images par seconde.
fn frame_rate(text: &str) -> Result<FrameRate, String> {
    let refused = || format!("frame_rate « {text} » : 30 ou 30000/1001, de 1 à 120");
    let (num, den) = text.split_once('/').unwrap_or((text, "1"));
    let num: u32 = num.trim().parse().map_err(|_| refused())?;
    let den: u32 = den.trim().parse().map_err(|_| refused())?;
    let rate = FrameRate::new(num, den).map_err(|_| refused())?;
    let per_second = f64::from(rate.num().get()) / f64::from(rate.den().get());
    if !(1.0..=120.0).contains(&per_second) {
        return Err(refused());
    }
    Ok(rate)
}

/// Vrai pour l'identifiant d'un générateur : `[a-z0-9-]`, 1 à 40
/// caractères.
fn is_id(id: &str) -> bool {
    let allowed = |byte: u8| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'-';
    (1..=40).contains(&id.len()) && id.bytes().all(allowed)
}
