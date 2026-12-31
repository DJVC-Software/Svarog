//! Les paramètres des outils du domaine `project` : `snake_case`,
//! `deny_unknown_fields`, une description par champ (ADR 0007).
//!
//! Ce que le schéma ne sait pas exprimer — la forme d'une fraction — est
//! déclaré `string` et validé ici, par les règles du domaine et par elles
//! seules : la cadence se lit comme le fichier de projet la lit, en
//! `"num/den"` d'écriture canonique (ADR 0003). Un décimal, un entier nu,
//! un signe, un zéro en tête sont refusés par `invalid_frame_rate`, avec la
//! phrase du domaine.
//!
//! Un chemin est un [`ToolPath`] et non une `String` : il n'y a pas d'autre
//! moyen d'en tirer un `Path` que `tools/paths.rs`, qui exige les racines
//! (SV-164). Le compilateur tient donc la règle au point d'usage.

use std::num::NonZeroU32;

use rmcp::schemars;
use serde::Deserialize;
use serde_json::{Value, json};
use svarog_timeline::{FrameRate, TimelineSettings};

use crate::error::adapter::INVALID_FRAME_RATE;
use crate::error::{ToolError, tool_error};
use crate::tools::paths::ToolPath;
use crate::tools::timeline::TrackKindParams;

/// Base de temps d'un projet neuf, en ticks par seconde.
///
/// 48 000 : la fréquence d'échantillonnage audio la plus répandue, celle
/// des timelines de référence du domaine ; un instant audio y tombe juste,
/// et la cadence vidéo aussi pour les cadences usuelles. Le ticket ne donne
/// pas ce réglage en paramètre, et un outil ne se donne pas un paramètre
/// que personne ne lui demande : il s'ajoutera avec l'outil qui le nomme.
const TIME_BASE: NonZeroU32 = match NonZeroU32::new(48_000) {
    Some(base) => base,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Paramètres de `project_new`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct NewParams {
    /// Chemin du fichier `.svarog` où le projet s'écrira : absolu, dans la
    /// forme de l'OS du serveur, sous une racine autorisée du serveur. Le
    /// fichier n'est écrit qu'à `project_save` ; son verrou
    /// `<chemin>.lock` l'est aussitôt.
    pub(super) path: ToolPath,
    /// Nom du projet, tel que son fichier le portera.
    pub(super) name: String,
    /// Cadence en trames par seconde, fraction `"num/den"` : `"25/1"`,
    /// `"30000/1001"`. Jamais un décimal (`"23.976"`) ni un entier nu
    /// (`"25"`).
    pub(super) frame_rate: String,
    /// Résolution de l'image de sortie, en pixels.
    pub(super) resolution: Resolution,
    /// Pistes posées dès la création, dans l'ordre, la première au fond :
    /// `[{ "kind": "video", "name": "Vidéo" }, { "kind": "audio", "name":
    /// "Voix" }]`. Leurs identifiants sont rendus dans `created_track_ids`,
    /// et leur nom les désigne ensuite (`track` dans `timeline_edit`).
    /// Aucune par défaut, et la réponse est alors un objet vide. Elles
    /// entrent à l'historique en un pas, `batch`.
    #[serde(default)]
    pub(super) tracks: Vec<TrackParams>,
}

/// Une piste posée par `project_new`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct TrackParams {
    /// Ce que la piste porte.
    pub(super) kind: TrackKindParams,
    /// Nom de la piste, tel que l'agent la nommera.
    pub(super) name: String,
    /// Ce que la piste portera est généré — rendu 3D, voix de synthèse —,
    /// ce que le contrôle `ai_label` signale (SV-474) ; faux par défaut.
    #[serde(default)]
    pub(super) synthetic: bool,
}

/// Largeur et hauteur de l'image de sortie, en pixels.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct Resolution {
    /// Largeur en pixels ; zéro est refusé.
    pub(super) width: u32,
    /// Hauteur en pixels ; zéro est refusé.
    pub(super) height: u32,
}

/// Paramètres de `project_open`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct OpenParams {
    /// Chemin du fichier `.svarog` à ouvrir : absolu, dans la forme de
    /// l'OS du serveur, sous une racine autorisée du serveur. Les médias
    /// que ce fichier nomme doivent l'être aussi ; sinon l'ouverture est
    /// refusée.
    pub(super) path: ToolPath,
}

/// Paramètres de `project_save` et de `project_close` : aucun.
///
/// La structure existe pour que `deny_unknown_fields` refuse ce qui n'en
/// est pas un, au lieu de l'ignorer (ADR 0007).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct NoParams {}

impl NewParams {
    /// Les réglages du montage, jugés par le domaine : la cadence lue comme
    /// le fichier la lit, la résolution jugée par
    /// [`TimelineSettings::new`].
    ///
    /// # Errors
    ///
    /// `invalid_frame_rate` si la cadence n'est pas une fraction que le
    /// domaine accepte ; `zero_resolution` si une dimension est nulle.
    pub(super) fn timeline(&self) -> Result<TimelineSettings, ToolError> {
        let rate = frame_rate(&self.frame_rate)?;
        let size = (self.resolution.width, self.resolution.height);
        Ok(TimelineSettings::new(TIME_BASE, rate, size)?)
    }
}

/// La cadence, lue par la grammaire du domaine : celle qu'il sérialise et
/// relit, sans second analyseur à la frontière.
///
/// Les trois refus possibles — pas une fraction, cadence nulle,
/// dénominateur nul — portent le même code : c'est le paramètre qui est
/// faux, et le message du domaine dit lequel des trois.
pub(in crate::tools) fn frame_rate(text: &str) -> Result<FrameRate, ToolError> {
    serde_json::from_value(Value::String(text.to_owned())).map_err(|refusal| {
        tool_error(INVALID_FRAME_RATE, refusal.to_string())
            .with_details(json!({ "parameter": "frame_rate" }))
    })
}
