//! Les paramètres de `text_layer_edit` : trois opérations, une par appel,
//! que le champ `op` discrimine (ADR 0007).
//!
//! La forme est celle de `timeline_edit` (`timeline/edit/params.rs`) : une
//! structure par opération, portée par une variante à un champ, pour que
//! `deny_unknown_fields` vaille par forme et que le schéma publie chacune
//! avec ses seuls champs, `op` en constante.
//!
//! **Les types de la frontière ne sont pas ceux du domaine.** `Anchor` et
//! `Align` se sérialisent en casse Pascal (`"BottomCenter"`), la forme du
//! fichier de projet ; l'ADR 0007 veut du `snake_case` à la frontière, et
//! la position, une paire `["1/2", "9/10"]` dans le fichier, se nomme ici
//! `{ x, y }`. Chaque énumération de la frontière se traduit vers celle du
//! domaine par un `match` sans joker (`style.rs`, `place.rs`).
//!
//! Ce que le schéma ne sait pas dire est jugé ici, avant toute écriture :
//! identifiants (`invalid_id`), temps (`invalid_time`, puis ce que le
//! domaine refuse d'un intervalle), couleurs (`invalid_color`), fractions
//! de la position (`invalid_position`), et un `update` vide
//! (`empty_update`). Ce qui passe est un [`Op`] : des valeurs du domaine,
//! plus une seule chaîne à relire. Ce que seul l'état dit — la piste, sa
//! nature, le voisinage, la longueur du texte, les bornes de l'image —,
//! c'est le domaine qui le juge, à l'écriture.

use rmcp::schemars;
use serde::Deserialize;
use svarog_timeline::{Anchor, LayerId, Ratio, TextPreset, TextStyle, TimeRange};

use crate::error::ToolError;
use crate::tools::ids;
use crate::tools::rhythm::Snap;
use crate::tools::timeline::nested;
use crate::tools::tracks::TrackRef;

use self::create::CreateParams;
use self::update::UpdateParams;
use super::batch::BatchParams;

pub(super) use self::changes::StyleChanges;
pub(crate) use self::look::{PresetParams, preset_name};
pub(super) use self::motion::{Cue, animation};

mod changes;
mod create;
mod look;
mod motion;
mod outline;
mod place;
mod shadow;
mod style;
mod update;

/// Paramètres de `text_layer_edit`.
// `schemars` écrit un `oneOf` d'objets sans `type` à la racine ; la
// spécification MCP veut que tout `inputSchema` porte `"type": "object"`,
// et `described_tool` refuse le schéma sans lui. Les trois formes sont
// des objets : le déclarer à la racine ne contredit aucune d'elles.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[schemars(extend("type" = "object"))]
#[serde(tag = "op", rename_all = "snake_case", deny_unknown_fields)]
pub(super) enum TextLayerParams {
    /// Pose un calque neuf sur une piste de nature `text`.
    Create(CreateParams),
    /// Change les seuls champs nommés d'un calque : chacun, absent ou
    /// `null`, garde la valeur en place, champ par champ jusque dans le
    /// style. Au moins un champ hors `layer_id`, sinon refusé en
    /// `empty_update`.
    Update(UpdateParams),
    /// Retire un calque.
    Delete(DeleteParams),
    /// Joue plusieurs opérations en un pas, tout ou rien.
    Batch(BatchParams),
}

/// Paramètres de `delete`.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
pub(super) struct DeleteParams {
    /// Calque retiré, forme décimale de l'identifiant que `create` a rendu
    /// ou que `timeline_inspect` liste : `"12"`.
    layer_id: String,
}

/// Le calque à poser, chaque valeur jugée. Son identifiant se tire à
/// l'écriture, sur le générateur de la timeline.
pub(super) struct Draft {
    /// Intervalle où il est visible.
    pub(super) range: TimeRange,
    /// Texte affiché.
    pub(super) content: String,
    /// Apparence.
    pub(super) style: TextStyle,
    /// Point du bloc de texte posé sur la position.
    pub(super) anchor: Option<Anchor>,
    /// Point de l'image, en fractions.
    pub(super) position: Option<(Ratio, Ratio)>,
    /// Entrée animée, durée encore à juger (SV-427).
    pub(super) entrance: Cue,
    /// Sortie animée.
    pub(super) exit: Cue,
    /// L'aimant du début, résolu avant la commande (SV-452, `snap.rs`).
    pub(super) snap: Option<Snap>,
    // Les deux derniers restent facultatifs jusqu'à l'écriture : absents,
    // le calque garde ce que `TextLayer::new` lui donne, le centre des deux
    // côtés. Le défaut vit dans le domaine seul ; la description publiée le
    // nomme, et une épreuve le relit sur un calque créé sans eux.
}

/// Ce qu'un `update` change, chaque valeur jugée ; `None` garde la valeur
/// en place.
pub(super) struct Changes {
    /// Intervalle neuf.
    pub(super) range: Option<TimeRange>,
    /// Texte neuf.
    pub(super) content: Option<String>,
    /// Modèle posé sur le style en place, avant les champs nommés.
    pub(super) preset: Option<TextPreset>,
    /// Champs du style à changer, un par un.
    pub(super) style: StyleChanges,
    /// Ancre neuve.
    pub(super) anchor: Option<Anchor>,
    /// Position neuve.
    pub(super) position: Option<(Ratio, Ratio)>,
    /// Entrée neuve, `Some(None)` pour la retirer (SV-427).
    pub(super) entrance: Option<Cue>,
    /// Sortie neuve.
    pub(super) exit: Option<Cue>,
    /// L'aimant du début, résolu avant la commande (SV-452, `snap.rs`).
    pub(super) snap: Option<Snap>,
}

/// Une opération dont chaque valeur a passé la frontière.
pub(super) enum Op {
    /// Poser un calque sur la piste désignée.
    Create(TrackRef, Draft),
    /// Changer des champs d'un calque.
    Update(LayerId, Changes),
    /// Retirer un calque.
    Delete(LayerId),
}

impl TextLayerParams {
    /// L'opération, ses chaînes lues et jugées.
    ///
    /// # Errors
    ///
    /// `invalid_id`, `invalid_time`, `invalid_color`, `invalid_position`,
    /// ce que le domaine refuse d'un intervalle (`empty_range`,
    /// `overflow`), `empty_update` pour un `update` qui ne nomme rien, et
    /// `nested_batch` pour un lot, qui n'est pas une opération seule.
    pub(super) fn op(self) -> Result<Op, ToolError> {
        match self {
            Self::Create(params) => params.op(),
            Self::Update(params) => params.op(),
            Self::Delete(params) => Ok(Op::Delete(ids::read(&params.layer_id, "layer_id")?)),
            Self::Batch(_) => Err(nested()),
        }
    }
}
