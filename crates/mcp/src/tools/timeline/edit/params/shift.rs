//! Les quatre opérations qui déplacent une borne ou un clip : `trim`,
//! `move`, `slip`, `slide`.
//!
//! Les trois qui prennent un écart prennent aussi `seen`, ce que l'appelant
//! a lu du clip et de son groupe de liens (`seen.rs`) ; `move`, dont
//! l'instant est absolu, non.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{ClipId, Edge, Timecode, Trim, TrimMode};

use crate::error::ToolError;
use crate::tools::rhythm::{Snap, SnapTo};
use crate::tools::tracks::{TRACK, TrackRef};
use crate::tools::{ids, time};

use super::Op;
use super::seen::{self, Seen, SeenParams};

/// Paramètres de `trim`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct TrimParams {
    /// Clip rogné, forme décimale de son identifiant.
    clip_id: String,
    /// Borne déplacée.
    edge: EdgeParams,
    /// De combien elle se déplace sur la piste, en `"num/den"` : positif
    /// vers la fin (`"1/2"`), négatif vers le début (`"-1/2"`). Un `in`
    /// positif ou un `out` négatif raccourcissent le clip, l'inverse
    /// l'allonge ; zéro ne change rien.
    delta: String,
    /// Ce que fait le reste de la piste.
    mode: TrimModeParams,
    /// Ce que l'appelant a lu du clip, recopié de son entrée dans
    /// `timeline_inspect`, en `"num/den"` : `position`, `duration` et
    /// `source` (`start`, `duration`), et dans `links` les autres clips de
    /// son groupe de liens. Facultatif ; absent, l'écart s'applique au
    /// clip tel qu'il est. Donné, et le clip ou son groupe changé depuis,
    /// l'appel est refusé par `stale_clip` sans rien écrire, et
    /// `details.found` et `details.links` les portent tels qu'ils sont.
    #[serde(default)]
    seen: Option<SeenParams>,
}

/// Paramètres de `move`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct MoveParams {
    /// Clip déplacé, forme décimale de son identifiant.
    clip_id: String,
    /// Piste d'arrivée, la sienne ou une autre, forme décimale de son
    /// identifiant. Ou bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste d'arrivée, par son nom exact.
    #[serde(default)]
    track: Option<String>,
    /// Instant où le clip commence après le déplacement : `"num/den"` ou
    /// `"HH:MM:SS.mmm"`.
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
}

/// Paramètres de `slip` et de `slide` : les mêmes deux champs, ce qui
/// bouge en diffère.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::timeline::edit) struct ShiftParams {
    /// Clip glissé, forme décimale de son identifiant.
    clip_id: String,
    /// Écart, en `"num/den"` : positif vers la fin, négatif vers le début
    /// (`"-1/2"`). En `slip`, il déplace la part jouée dans le média et
    /// laisse le clip en place ; en `slide`, il déplace le clip et rogne
    /// ses voisins d'autant.
    delta: String,
    /// Ce que l'appelant a lu du clip, recopié de son entrée dans
    /// `timeline_inspect`, en `"num/den"` : `position`, `duration` et
    /// `source` (`start`, `duration`), et dans `links` les autres clips de
    /// son groupe de liens. Facultatif ; absent, l'écart s'applique au
    /// clip tel qu'il est. Donné, et le clip ou son groupe changé depuis,
    /// l'appel est refusé par `stale_clip` sans rien écrire, et
    /// `details.found` et `details.links` les portent tels qu'ils sont.
    #[serde(default)]
    seen: Option<SeenParams>,
}

/// Borne d'un clip que le rognage déplace.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline::edit) enum EdgeParams {
    /// Le point d'entrée : où le clip commence, sur la piste et dans la
    /// source.
    In,
    /// Le point de sortie : où il finit.
    Out,
}

/// Ce que le rognage fait du reste de la piste.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(rename_all = "snake_case")]
pub(in crate::tools::timeline::edit) enum TrimModeParams {
    /// La borne seule bouge ; un voisin bloque une borne étendue jusqu'à
    /// lui.
    Plain,
    /// Le clip garde sa place, et ce qui suit recule ou avance de ce qu'il
    /// gagne ou perd.
    Ripple,
}

impl TrimParams {
    /// Le rognage, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le clip, `invalid_time` sur l'écart ou sur `seen`.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let trim = Trim {
            edge: self.edge.edge(),
            delta: time::read(&self.delta, "delta")?,
            mode: self.mode.mode(),
        };
        let clip = ids::read(&self.clip_id, "clip_id")?;
        Ok(Op::Trim(clip, trim, seen::read(self.seen)?))
    }
}

impl MoveParams {
    /// Le déplacement, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le clip ou la piste, `invalid_time` sur l'instant.
    pub(in crate::tools::timeline::edit) fn op(self) -> Result<Op, ToolError> {
        let track = TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?;
        let at = time::read(&self.at, "at")?;
        let snap = Snap::read(self.snap, self.music_clip_id.as_deref())?;
        Ok(Op::Move(ids::read(&self.clip_id, "clip_id")?, track, at).snapped(snap))
    }
}

impl ShiftParams {
    /// Le glissement de la source.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le clip, `invalid_time` sur l'écart ou sur `seen`.
    pub(in crate::tools::timeline::edit) fn slip(self) -> Result<Op, ToolError> {
        let (clip, delta, seen) = self.read()?;
        Ok(Op::Slip(clip, delta, seen))
    }

    /// Le glissement du clip entre ses voisins.
    ///
    /// # Errors
    ///
    /// Les mêmes que [`ShiftParams::slip`].
    pub(in crate::tools::timeline::edit) fn slide(self) -> Result<Op, ToolError> {
        let (clip, delta, seen) = self.read()?;
        Ok(Op::Slide(clip, delta, seen))
    }

    /// Le clip, l'écart et `seen`, jugés une seule fois pour les deux
    /// formes.
    fn read(self) -> Result<(ClipId, Timecode, Option<Seen>), ToolError> {
        Ok((
            ids::read(&self.clip_id, "clip_id")?,
            time::read(&self.delta, "delta")?,
            seen::read(self.seen)?,
        ))
    }
}

impl EdgeParams {
    /// La borne du domaine.
    const fn edge(&self) -> Edge {
        match self {
            Self::In => Edge::In,
            Self::Out => Edge::Out,
        }
    }
}

impl TrimModeParams {
    /// Le mode du domaine.
    const fn mode(&self) -> TrimMode {
        match self {
            Self::Plain => TrimMode::Plain,
            Self::Ripple => TrimMode::Ripple,
        }
    }
}
