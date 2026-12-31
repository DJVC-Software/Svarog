//! `create` : un calque neuf, son style entier.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::TextLayer;

use crate::error::ToolError;
use crate::tools::rhythm::{Snap, SnapTo};
use crate::tools::timeline::RangeParams;
use crate::tools::tracks::{TRACK, TrackRef};

use super::look::{PlacementParams, PresetParams};
use super::motion::{AnimationParams, Cue};
use super::place::{AnchorParams, PositionParams, placed};
use super::style::StyleParams;
use super::{Draft, Op};

/// Paramètres de `create`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct CreateParams {
    /// Piste qui reçoit le calque, forme décimale de son identifiant :
    /// `"12"`. Elle doit être de nature `text` : `timeline_edit` en crée
    /// une par `{ "op": "add_track", "kind": "text", "name": "Titres" }`.
    /// Ou bien `track`.
    #[serde(default)]
    track_id: Option<String>,
    /// Piste qui reçoit le calque, par son nom exact (`"Titres"`), à la
    /// place de `track_id`.
    #[serde(default)]
    track: Option<String>,
    /// Intervalle où le calque est visible. Deux calques d'une même piste
    /// ne partagent aucun instant.
    range: RangeParams,
    /// Aimante le début de `range` sur le repère le plus proche de la
    /// musique (SV-452), la durée gardée : `beat` un temps, `bar` un début
    /// de mesure, `drop` un drop, à une demi-période au plus ; plus loin
    /// rien ne bouge. `frame` arrondit le début et la durée à la trame la
    /// plus proche, au lieu du refus `off_frame` (SV-474). La réponse dit
    /// de combien dans `snapped`. Aucun par défaut.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Le clip de musique dont `snap` lit les repères ; par défaut, ceux
    /// des pistes guide s'il y en a (SV-485), sinon ceux des pistes de
    /// musique (ducking, ou nom « Musique »).
    #[serde(default)]
    music_clip_id: Option<String>,
    /// Texte affiché, tel quel ; au-delà de `maxLength` caractères, le
    /// domaine le refuse en `text_too_long`, et un caractère de commande
    /// autre que la tabulation et le saut de ligne en `text_control_char`.
    // La borne est celle du domaine, publiée depuis sa constante : un
    // littéral ici finirait par dire un autre nombre que le refus. Ce n'est
    // qu'une annotation, `rmcp` ne valide pas le schéma.
    #[schemars(length(max = TextLayer::MAX_CONTENT_CHARS))]
    content: String,
    /// Apparence du texte.
    style: StyleParams,
    /// Modèle de style prêt, posé sur la police, le corps et l'alignement
    /// de `style` avant ses autres champs : un champ nommé gagne ; aucun
    /// par défaut.
    #[serde(default)]
    preset: Option<PresetParams>,
    /// Placement prêt, qui pose l'ancre et la position ; exclusif de
    /// `anchor` et de `position`, aucun par défaut.
    #[serde(default)]
    placement: Option<PlacementParams>,
    /// Point du bloc de texte posé sur `position` ; `center` par défaut.
    #[serde(default)]
    anchor: Option<AnchorParams>,
    /// Point de l'image où l'ancre se pose ; le centre de l'image,
    /// `{ "x": "1/2", "y": "1/2" }`, par défaut.
    #[serde(default)]
    position: Option<PositionParams>,
    /// Entrée animée, au début de l'intervalle ; aucune par défaut.
    #[serde(default)]
    entrance: Option<AnimationParams>,
    /// Sortie animée, à la fin de l'intervalle ; aucune par défaut.
    #[serde(default)]
    exit: Option<AnimationParams>,
}

impl CreateParams {
    /// Le calque à poser, ses chaînes jugées.
    ///
    /// # Errors
    ///
    /// Ceux de [`TrackRef::read`] sur la piste ; `invalid_time`, `empty_range` ou
    /// `overflow` sur l'intervalle ; `invalid_color` sur une couleur ;
    /// `invalid_position` sur une coordonnée ; `exclusive_params` sur un
    /// placement nommé avec une ancre ou une position ; `invalid_time` sur
    /// la durée d'un geste.
    pub(in crate::tools::text_layer) fn op(self) -> Result<Op, ToolError> {
        let track = TrackRef::read(self.track_id.as_deref(), self.track, TRACK)?;
        let (anchor, position) = placed(self.placement, self.anchor, self.position)?;
        let preset = self.preset.map(PresetParams::preset);
        let draft = Draft {
            range: self.range.range()?,
            content: self.content,
            style: self.style.style(preset)?,
            anchor,
            position,
            entrance: cue(self.entrance, "entrance.duration")?,
            exit: cue(self.exit, "exit.duration")?,
            snap: Snap::read(self.snap, self.music_clip_id.as_deref())?,
        };
        Ok(Op::Create(track, draft))
    }
}

/// Le geste de `params`, lu ; aucun sans paramètre.
fn cue(params: Option<AnimationParams>, parameter: &'static str) -> Result<Cue, ToolError> {
    Ok(params
        .map(|params| params.cue(parameter))
        .transpose()?
        .flatten())
}
