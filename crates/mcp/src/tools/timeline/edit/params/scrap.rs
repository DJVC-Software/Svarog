//! Les cinq opérations qui retirent ou ajoutent : `ripple_delete`, `lift`,
//! `extract`, `add_track`, `remove_track`.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::TrackKind;

use crate::error::ToolError;
use crate::tools::ids;
use crate::tools::tracks::{TRACK, TrackRef};

use super::super::super::params::RangeParams;
use super::Op;

/// Paramètres de `ripple_delete`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct RippleDeleteParams {
    /// Piste où retirer, forme décimale de son identifiant. Ou bien
    /// `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste où retirer, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Clip retiré, forme décimale de son identifiant ; ce qui le suivait
    /// avance de sa durée.
    clip_id: String,
}

/// Paramètres de `lift`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct LiftParams {
    /// Piste vidée, forme décimale de son identifiant. Ou bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste vidée, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Intervalle vidé ; le trou reste, et rien ne se décale.
    range: RangeParams,
}

/// Paramètres de `extract`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct ExtractParams {
    /// Intervalle vidé sur toutes les pistes, le trou refermé ; les
    /// pistes verrouillées ne bougent pas.
    range: RangeParams,
}

/// Paramètres de `add_track`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct AddTrackParams {
    /// Ce que la piste porte.
    kind: TrackKindParams,
    /// Nom de la piste, tel que l'agent la relira : `"V1"`, `"Voix"`.
    name: String,
}

/// Paramètres de `remove_track`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct RemoveTrackParams {
    /// Piste retirée, forme décimale de son identifiant ; ce qu'elle
    /// portait part avec elle.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste retirée, par son nom exact, à la place de `track_id`.
    #[serde(default)]
    track: Option<String>,
}

/// Ce qu'une piste porte.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools) enum TrackKindParams {
    /// Images.
    Video,
    /// Son.
    Audio,
    /// Sous-titres.
    Subtitle,
    /// Calques texte : titres, cartons.
    Text,
}

impl RippleDeleteParams {
    /// Le retrait, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste, `invalid_id` sur le clip.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::RippleDelete(
            TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?,
            ids::read(&self.clip_id, "clip_id")?,
        ))
    }
}

impl LiftParams {
    /// Le vidage d'une piste, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste ; `invalid_time`, `empty_range` ou
    /// `overflow` sur l'intervalle.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::Lift(
            TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?,
            self.range.range()?,
        ))
    }
}

impl ExtractParams {
    /// Le vidage de toutes les pistes.
    ///
    /// # Errors
    ///
    /// `invalid_time`, `empty_range` ou `overflow` sur l'intervalle.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::Extract(self.range.range()?))
    }
}

impl AddTrackParams {
    /// La piste à ajouter.
    ///
    /// Rien à juger : le nom est libre, et la sorte est close par le
    /// schéma. C'est la seule des vingt-trois formes qui ne refuse rien, et
    /// elle ne rend donc pas de `Result`.
    pub(in crate::tools::timeline::edit) fn op(self) -> Op {
        Op::AddTrack(self.kind.kind(), self.name)
    }
}

impl RemoveTrackParams {
    /// La piste à retirer.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        Ok(Op::RemoveTrack(TrackRef::read(
            self.track_id.as_deref(),
            self.track,
            TRACK,
        )?))
    }
}

impl TrackKindParams {
    /// La sorte du domaine.
    pub(in crate::tools) const fn kind(&self) -> TrackKind {
        match self {
            Self::Video => TrackKind::Video,
            Self::Audio => TrackKind::Audio,
            Self::Subtitle => TrackKind::Subtitle,
            Self::Text => TrackKind::Text,
        }
    }
}
