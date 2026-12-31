//! `update` : les seuls champs nommés d'un calque, le style champ par champ.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::TextLayer;

use crate::error::adapter::EMPTY_UPDATE;
use crate::error::{ToolError, tool_error};
use crate::tools::ids;
use crate::tools::rhythm::{Snap, SnapTo};
use crate::tools::timeline::RangeParams;

use super::look::{PlacementParams, PresetParams};
use super::motion::{AnimationParams, Cue};
use super::place::{AnchorParams, PositionParams, placed};
use super::style::StylePatch;
use super::{Changes, Op};

/// Paramètres de `update`. Au moins un champ hors `layer_id` ; chacun
/// absent, ou `null`, garde sa valeur.
// Ce commentaire-ci n'est pas publié : le schéma prend celui de la
// variante `Update` (`params.rs`), qui doit donc porter la règle. Chaque
// champ nomme en plus son défaut, la valeur en place (ADR 0007).
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(in crate::tools::text_layer) struct UpdateParams {
    /// Calque changé, forme décimale de l'identifiant que `create` a rendu
    /// ou que `timeline_inspect` liste : `"12"`.
    layer_id: String,
    /// Intervalle neuf, entier : le calque s'y déplace sur sa piste ;
    /// celui en place par défaut.
    #[serde(default)]
    range: Option<RangeParams>,
    /// Aimante le début du calque — celui de `range`, ou celui en place —
    /// sur le repère le plus proche de la musique (SV-452), la durée
    /// gardée : `beat`, `bar` ou `drop`, à une demi-période au plus ; plus
    /// loin rien ne bouge. `frame` arrondit le début et la durée à la
    /// trame la plus proche (SV-474). La réponse dit de combien dans
    /// `snapped`. Aucun par défaut.
    #[serde(default)]
    snap: Option<SnapTo>,
    /// Le clip de musique dont `snap` lit les repères ; par défaut, ceux
    /// des pistes guide s'il y en a (SV-485), sinon ceux des pistes de
    /// musique.
    #[serde(default)]
    music_clip_id: Option<String>,
    /// Texte neuf, tel quel ; celui en place par défaut. Au-delà de
    /// `maxLength` caractères, le domaine le refuse en `text_too_long`, et
    /// un caractère de commande autre que la tabulation et le saut de ligne
    /// en `text_control_char`.
    #[schemars(length(max = TextLayer::MAX_CONTENT_CHARS))]
    #[serde(default)]
    content: Option<String>,
    /// Modèle de style prêt, posé sur le style en place avant les champs
    /// de `style` : il garde la police, le corps et l'alignement ; aucun par
    /// défaut.
    #[serde(default)]
    preset: Option<PresetParams>,
    /// Champs du style à changer, chacun facultatif ; le style en place par
    /// défaut.
    #[serde(default)]
    style: Option<StylePatch>,
    /// Placement prêt, qui pose l'ancre et la position ; exclusif de
    /// `anchor` et de `position`, aucun par défaut.
    #[serde(default)]
    placement: Option<PlacementParams>,
    /// Ancre neuve ; celle en place par défaut, `null` compris.
    #[serde(default)]
    anchor: Option<AnchorParams>,
    /// Position neuve, entière ; celle en place par défaut, `null` compris :
    /// seul `create` pose le centre de l'image faute de position.
    #[serde(default)]
    position: Option<PositionParams>,
    /// Entrée animée neuve, `{ "kind": "none" }` pour la retirer ; celle
    /// en place par défaut, `null` compris.
    #[serde(default)]
    entrance: Option<AnimationParams>,
    /// Sortie animée neuve, `{ "kind": "none" }` pour la retirer ; celle
    /// en place par défaut, `null` compris.
    #[serde(default)]
    exit: Option<AnimationParams>,
}

impl UpdateParams {
    /// Les changements, leurs chaînes jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id` sur le calque ; `invalid_time`, `empty_range` ou
    /// `overflow` sur l'intervalle ; `invalid_color` sur une couleur ;
    /// `invalid_position` sur une coordonnée ; `exclusive_params` sur un
    /// placement nommé avec une ancre ou une position ; `invalid_time` sur
    /// la durée d'un geste ; `empty_update` si rien n'est nommé à changer.
    pub(in crate::tools::text_layer) fn op(self) -> Result<Op, ToolError> {
        let layer = ids::read(&self.layer_id, "layer_id")?;
        let (anchor, position) = placed(self.placement, self.anchor, self.position)?;
        let changes = Changes {
            range: self.range.map(RangeParams::range).transpose()?,
            content: self.content,
            preset: self.preset.map(PresetParams::preset),
            style: self.style.unwrap_or_default().changes()?,
            anchor,
            position,
            entrance: changed(self.entrance, "entrance.duration")?,
            exit: changed(self.exit, "exit.duration")?,
            snap: Snap::read(self.snap, self.music_clip_id.as_deref())?,
        };
        if changes.is_empty() {
            return Err(tool_error(EMPTY_UPDATE, "update sans champ à changer"));
        }
        Ok(Op::Update(layer, changes))
    }
}

impl Changes {
    /// Rien à changer : ni champ du calque, ni champ du style.
    const fn is_empty(&self) -> bool {
        self.range.is_none()
            && self.content.is_none()
            && self.preset.is_none()
            && self.style.is_empty()
            && self.anchor.is_none()
            && self.position.is_none()
            && self.entrance.is_none()
            && self.exit.is_none()
            && self.snap.is_none()
    }
}

/// Le geste neuf de `params`, lu ; `None` garde celui en place.
fn changed(
    params: Option<AnimationParams>,
    parameter: &'static str,
) -> Result<Option<Cue>, ToolError> {
    params.map(|params| params.cue(parameter)).transpose()
}
