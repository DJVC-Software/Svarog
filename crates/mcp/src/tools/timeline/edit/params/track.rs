//! `set_track` : le nom, le silence, le verrou, le volume, le solo, le
//! panoramique, le ducking, le marquage synthétique ou la piste guide
//! d'une piste (SV-272, SV-413, SV-414, SV-474, SV-485).
//!
//! **Il en prend plusieurs** (SV-474), joués en un lot du domaine, un pas
//! `batch`, tout ou rien (`edit/setting.rs`).

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Pan, Volume};

use crate::error::ToolError;
use crate::tools::tracks::{TRACK, TrackRef};

use super::Op;
use super::duck::{DuckParams, PendingDuck};
use super::scalar::{pan, volume};
use super::single::several;

/// Paramètres de `set_track`. Un champ au moins hors `track_id`.
// Ce commentaire-ci n'est pas publié : le schéma prend celui de la
// variante `SetTrack` (`params.rs`), qui porte donc la règle.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SetTrackParams {
    /// Piste réglée, forme décimale de son identifiant. Ou bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste réglée, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Nom neuf, tel que l'agent la relira ; celui en place par défaut.
    #[serde(default)]
    name: Option<String>,
    /// Muette (`true`) ou non ; l'état en place par défaut.
    #[serde(default)]
    muted: Option<bool>,
    /// Verrouillée (`true`) ou non ; l'état en place par défaut.
    #[serde(default)]
    locked: Option<bool>,
    /// Volume au mélange, en centièmes du niveau des médias : `100` les
    /// joue tels quels, `0` les tait, `400` au plus ; celui en place par
    /// défaut.
    #[serde(default)]
    volume: Option<u16>,
    /// En solo (`true`) ou non : dès qu'une piste qui porte du son est en
    /// solo, seules celles en solo s'entendent au rendu ; l'image reste.
    /// L'état en place par défaut.
    #[serde(default)]
    solo: Option<bool>,
    /// Panoramique au mélange, de `-100` (tout à gauche) à `100` (tout à
    /// droite), `0` au centre : le canal opposé baisse d'autant de
    /// centièmes ; celui en place par défaut.
    #[serde(default)]
    #[schemars(range(min = -100, max = 100))]
    pan: Option<i32>,
    /// Ducking (SV-414) : la piste baisse de `depth` dB pendant les clips
    /// de la piste `under`, avec des rampes de 250 ms ; `depth: 0` le
    /// retire.
    #[serde(default)]
    duck: Option<DuckParams>,
    /// Ce que la piste porte est généré (`true`) — rendu 3D, image ou voix
    /// de synthèse —, ce que le contrôle `ai_label` signale (SV-474) ; le
    /// rendu n'en change rien. L'état en place par défaut.
    #[serde(default)]
    synthetic: Option<bool>,
    /// Piste guide (`true`, SV-485), sur une piste audio : elle s'entend
    /// en lecture, montre sa forme d'onde et ses temps, et n'entre dans
    /// aucun rendu — ni export, ni variante, ni piste séparée, ni mesure
    /// du master. L'aimant `snap` lit ses temps. L'état en place par
    /// défaut.
    #[serde(default)]
    guide: Option<bool>,
}

/// Le réglage d'une piste que l'appel nomme.
pub(in crate::tools::timeline::edit) enum TrackSetting {
    /// Son nom.
    Name(String),
    /// Muette ou non.
    Muted(bool),
    /// Verrouillée ou non.
    Locked(bool),
    /// Son volume.
    Volume(Volume),
    /// En solo ou non.
    Solo(bool),
    /// Son panoramique.
    Pan(Pan),
    /// Son ducking, ou aucun.
    Duck(Option<PendingDuck>),
    /// Marquée synthétique ou non.
    Synthetic(bool),
    /// Piste guide ou non (SV-485).
    Guide(bool),
}

impl SetTrackParams {
    /// Le réglage, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste ; `invalid_volume` sur un volume hors
    /// bornes ; `invalid_params` sur un panoramique hors bornes ;
    /// `empty_update` si aucun réglage n'est nommé.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let track = TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?;
        let volume = self.volume.map(volume).transpose()?;
        let pan = self.pan.map(pan).transpose()?;
        let duck = self.duck.map(DuckParams::duck).transpose()?;
        let settings = several(
            "set_track",
            [
                ("name", self.name.map(TrackSetting::Name)),
                ("muted", self.muted.map(TrackSetting::Muted)),
                ("locked", self.locked.map(TrackSetting::Locked)),
                ("volume", volume.map(TrackSetting::Volume)),
                ("solo", self.solo.map(TrackSetting::Solo)),
                ("pan", pan.map(TrackSetting::Pan)),
                ("duck", duck.map(TrackSetting::Duck)),
                ("synthetic", self.synthetic.map(TrackSetting::Synthetic)),
                ("guide", self.guide.map(TrackSetting::Guide)),
            ],
        )?;
        Ok(Op::SetTrack(track, settings))
    }
}
