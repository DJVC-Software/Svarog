//! Les trois opérations qui posent ou coupent un clip : `insert`,
//! `overwrite`, `split`.

use rmcp::schemars;
use serde::Deserialize;

use crate::error::ToolError;
use crate::tools::rhythm::{Snap, SnapTo};
use crate::tools::time;
use crate::tools::tracks::{TRACK, TrackRef};

use super::Op;
use super::instants::Instants;
use super::sound::Sound;
pub(in crate::tools::timeline::edit) use super::source::SourceParams;
use super::source::frozen;

/// Paramètres de `insert`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct InsertParams {
    /// Piste qui reçoit le clip, forme décimale de son identifiant :
    /// `"12"`. Ou bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste qui reçoit le clip, par son nom exact (`"Voix"`), à la place
    /// de `track_id`.
    #[serde(default)]
    track: Option<String>,
    /// Instant où le clip commence, et depuis lequel ce qui suit recule :
    /// `"num/den"` (`"5/2"`), `"HH:MM:SS.mmm"` (`"00:00:02.500"`) ou
    /// secondes (`"2.5"`).
    at: String,
    /// Aimante `at` sur le repère le plus proche de la musique (SV-452) :
    /// `beat` un temps, `bar` un début de mesure, `drop` un drop, à une
    /// demi-période au plus ; plus loin rien ne bouge. `frame` arrondit
    /// à la trame la plus proche chaque temps hors trame de l'opération,
    /// au lieu du refus `off_frame` (SV-474). La réponse dit de combien
    /// dans `snapped`. Aucun par défaut.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Le clip de musique dont `snap` lit les repères ; par défaut, ceux
    /// des pistes guide s'il y en a (SV-485), sinon ceux des pistes de
    /// musique (ducking, ou nom « Musique »).
    #[serde(default)]
    music_clip_id: Option<String>,
    /// Part du média que le clip joue.
    source: SourceParams,
    /// Reculer aussi les autres pistes, les verrouillées exceptées ; faux
    /// par défaut, et seule la piste visée bouge.
    #[serde(default)]
    ripple_all_tracks: Option<bool>,
    /// Volume du son du clip, comme `set_clip` : `100` tel quel, `0`
    /// muet, `400` au plus ; `100` par défaut.
    #[serde(default)]
    volume: Option<u16>,
    /// Fondu d'entrée du son, comme `set_clip` ; aucun par défaut. Les
    /// deux fondus tiennent dans la durée du clip, `fades_too_long` sinon.
    #[serde(default)]
    fade_in: Option<String>,
    /// Fondu de sortie du son, comme `set_clip` ; aucun par défaut.
    #[serde(default)]
    fade_out: Option<String>,
    /// Arrêt sur image (SV-428) : la trame de la timeline qui commence en
    /// `source.start`, tenue cette durée, sans son — `"2"` pour deux
    /// secondes. `source.duration` ne s'écrit pas avec lui
    /// (`exclusive_params`).
    #[serde(default)]
    freeze: Option<String>,
}

/// Paramètres de `overwrite`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct OverwriteParams {
    /// Piste qui reçoit le clip, forme décimale de son identifiant. Ou
    /// bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste qui reçoit le clip, par son nom exact, à la place de
    /// `track_id`.
    #[serde(default)]
    track: Option<String>,
    /// Instant où le clip commence ; ce qu'il recouvre est rogné ou
    /// retiré, et rien ne se décale.
    at: String,
    /// Aimante `at` sur le repère le plus proche de la musique (SV-452) :
    /// `beat` un temps, `bar` un début de mesure, `drop` un drop, à une
    /// demi-période au plus ; plus loin rien ne bouge. `frame` arrondit
    /// à la trame la plus proche chaque temps hors trame de l'opération,
    /// au lieu du refus `off_frame` (SV-474). La réponse dit de combien
    /// dans `snapped`. Aucun par défaut.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Le clip de musique dont `snap` lit les repères ; par défaut, ceux
    /// des pistes guide s'il y en a (SV-485), sinon ceux des pistes de
    /// musique (ducking, ou nom « Musique »).
    #[serde(default)]
    music_clip_id: Option<String>,
    /// Part du média que le clip joue.
    source: SourceParams,
    /// Volume du son du clip, comme `set_clip` : `100` tel quel, `0`
    /// muet, `400` au plus ; `100` par défaut.
    #[serde(default)]
    volume: Option<u16>,
    /// Fondu d'entrée du son, comme `set_clip` ; aucun par défaut. Les
    /// deux fondus tiennent dans la durée du clip, `fades_too_long` sinon.
    #[serde(default)]
    fade_in: Option<String>,
    /// Fondu de sortie du son, comme `set_clip` ; aucun par défaut.
    #[serde(default)]
    fade_out: Option<String>,
}

/// Paramètres de `split`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct SplitParams {
    /// Piste où couper, forme décimale de son identifiant. Ou bien
    /// `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste où couper, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Instant de la coupe, ou liste d'instants (SV-474) : chacun doit
    /// tomber dans un clip, ses bornes exclues. Une liste coupe en un seul
    /// pas, dans l'ordre de la piste, et `created_clip_ids` rend les
    /// morceaux dans cet ordre, chacun une fois.
    at: Instants,
    /// Aimante `at` sur le repère le plus proche de la musique (SV-452) :
    /// `beat` un temps, `bar` un début de mesure, `drop` un drop, à une
    /// demi-période au plus ; plus loin rien ne bouge. `frame` arrondit
    /// à la trame la plus proche chaque temps hors trame de l'opération,
    /// au lieu du refus `off_frame` (SV-474). La réponse dit de combien
    /// dans `snapped`. Aucun par défaut.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Le clip de musique dont `snap` lit les repères ; par défaut, ceux
    /// des pistes guide s'il y en a (SV-485), sinon ceux des pistes de
    /// musique (ducking, ou nom « Musique »).
    #[serde(default)]
    music_clip_id: Option<String>,
}

impl InsertParams {
    /// L'insertion, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Celles de [`SourceParams::pending`], celles de [`TrackRef::read`],
    /// `invalid_time` sur l'instant ou un fondu, `invalid_volume`.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let at = time::read(&self.at, "at")?;
        let track = TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?;
        // Le domaine n'a pas de défaut à lui : c'est l'outil qui dit que
        // sans demande, seule la piste visée bouge.
        let ripple_all = self.ripple_all_tracks.unwrap_or(false);
        let sound = Sound::read(
            self.volume,
            self.fade_in.as_deref(),
            self.fade_out.as_deref(),
        )?;
        let mut pending = self.source.pending(at, sound)?;
        if let Some(hold) = self.freeze {
            pending.source = frozen(pending.source, time::read(&hold, "freeze")?)?;
        }
        let snap = Snap::read(self.snap, self.music_clip_id.as_deref())?;
        Ok(Op::Insert(pending, track, ripple_all).snapped(snap))
    }

    /// La source, que l'import des chemins lit (SV-430).
    pub(in crate::tools::timeline::edit) const fn source(&self) -> &SourceParams {
        &self.source
    }

    /// La source, que l'import des chemins réécrit (SV-430).
    pub(in crate::tools::timeline::edit) const fn source_mut(&mut self) -> &mut SourceParams {
        &mut self.source
    }
}

impl OverwriteParams {
    /// Le recouvrement, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Celles de [`SourceParams::pending`], celles de [`TrackRef::read`],
    /// `invalid_time` sur l'instant ou un fondu, `invalid_volume`.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let at = time::read(&self.at, "at")?;
        let track = TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?;
        let sound = Sound::read(
            self.volume,
            self.fade_in.as_deref(),
            self.fade_out.as_deref(),
        )?;
        let snap = Snap::read(self.snap, self.music_clip_id.as_deref())?;
        Ok(Op::Overwrite(self.source.pending(at, sound)?, track).snapped(snap))
    }

    /// La source, que l'import des chemins lit (SV-430).
    pub(in crate::tools::timeline::edit) const fn source(&self) -> &SourceParams {
        &self.source
    }

    /// La source, que l'import des chemins réécrit (SV-430).
    pub(in crate::tools::timeline::edit) const fn source_mut(&mut self) -> &mut SourceParams {
        &mut self.source
    }
}

impl SplitParams {
    /// La coupe, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Celles de [`TrackRef::read`] et d'[`Instants::read`].
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let snap = Snap::read(self.snap, self.music_clip_id.as_deref())?;
        Ok(Op::Split(
            TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?,
            self.at.read()?,
        )
        .snapped(snap))
    }
}
