//! `text_layer_edit` : créer, changer, retirer un calque texte (SV-145),
//! le premier outil du domaine `text_layer` (ADR 0007).
//!
//! **Un outil à lui, pas trois opérations de plus de `timeline_edit`.** Le
//! domaine `text_layer` est dans la liste fermée de l'ADR, dont le
//! catalogue nomme `text_layer_edit` ; un calque se désigne par son
//! identifiant et porte un style, deux choses qu'aucune des vingt-trois
//! opérations de montage ne manipule. Ce qu'il garde de `timeline_edit`, c'est
//! la forme : `op` en discriminant, chaque écriture passée par
//! [`ProjectService::command`](svarog_project::ProjectService::command) —
//! donc défaisable, et sauvegardée —, la même réponse à la liste près.
//!
//! **Les noms dans l'historique** sont `text_layer_create`,
//! `text_layer_update` et `text_layer_delete` (`timeline/history/kind.rs`) :
//! le nom de l'outil sans `_edit`, suivi de la valeur de `op`.
//!
//! **Un refus du domaine arrive niché sous `command`**, comme pour
//! `timeline_edit` : piste inconnue ou d'une autre nature, borne hors
//! trame, chevauchement, calque inconnu, texte trop long ou portant un
//! caractère de commande, position hors de l'image. Les refus de
//! forme — identifiant, temps, couleur, fraction, `update` vide — sont
//! jugés avant la commande et sortent à plat.
//!
//! **Les modèles et les placements** (SV-423) : `preset` pose un modèle de
//! style avant les champs nommés du style, `placement` une ancre et une
//! position prêtes (`params/look.rs`).
//!
//! **Ce que l'outil ne fait pas.** Il ne rend pas le calque après
//! l'écriture : `timeline_inspect` le relit, plage, texte, style, ancre et
//! position compris (`written.rs`). Il ne juge pas la police : une famille
//! absente du poste fait échouer le rendu, pas l'écriture.

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::Value;
use svarog_timeline::{Editor, Error, LayerId};

use crate::error::{ToolError, ToolFailure};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

use self::params::{Op, TextLayerParams};
pub(crate) use self::params::{PresetParams, preset_name};
use self::report::{Done, report};
pub(crate) use self::written::placed_style;

mod batch;
mod params;
mod report;
mod snap;
#[cfg(test)]
mod tests;
mod write;
mod written;

/// Le nom de l'outil (ADR 0007, `domaine_action`).
const EDIT: &str = "text_layer_edit";

/// Ce que l'agent lit du catalogue avant d'appeler.
const EDIT_DESCRIPTION: &str = "Crée, change ou retire un calque texte — titre, carton — sur la \
    timeline du projet ouvert : une opération par appel, que le champ op nomme ; batch joue ops, \
    plusieurs opérations écrites comme des appels seuls, dans l'ordre, tout ou rien, en un seul \
    pas d'historique nommé batch (un refus au rang k n'écrit rien : batch_failed). create pose un \
    calque sur une piste de nature text, que timeline_edit crée par add_track avec kind « text », \
    désignée par track_id ou par son nom exact, track ; \
    update change les seuls champs qu'il nomme, le style champ par champ — absent ou null, un champ \
    garde sa valeur, et « none » retire un contour, un fond ou une ombre ; preset pose un modèle \
    de style prêt (tiktok, neon, classic_subtitle, youtube_title, minimal, episode, badge, pill) \
    avant les champs nommés du style — un fond déjà posé reste, et coupe alors le contour et \
    l'ombre du modèle ; un fond sans marge en reçoit 0,35 × le corps ; un geste sans durée prend \
    celle d'usage arrondie à l'image près —, placement une ancre et une position prêtes (top, upper_third, center, lower_third, \
    bottom) ; snap (beat, bar ou drop) pose le début du calque sur le temps, la mesure ou le drop \
    le plus proche de la musique, sa durée gardée, et snapped dit de combien ; delete retire un calque. Temps en « num/den », « HH:MM:SS.mmm » ou secondes (« 1.48 »), \
    couleurs en « #rrggbbaa », position en fractions « num/den » de la largeur et de la hauteur \
    de l'image. Les deux bornes d'un calque posé ou déplacé sont des multiples de la durée d'une \
    trame, que la cadence du projet donne : une borne entre deux trames est refusée (code \
    off_frame), et le refus porte la trame qui la contient ; snap frame arrondit à la place le \
    début et la durée à la trame la plus proche, et snapped dit l'écart le plus grand \
    (max_offset). Rend les identifiants créés, la durée \
    après l'opération et le rang de l'historique ; timeline_undo défait chaque opération sous le \
    nom text_layer_create, text_layer_update ou text_layer_delete. Une écriture ferme ce qui \
    pouvait se refaire. Un refus n'écrit rien. Refusé si aucun projet n'est ouvert.";

/// Les routes du domaine `text_layer`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![ToolRoute::new(
        described_tool::<TextLayerParams>(EDIT, EDIT_DESCRIPTION)?,
        SvarogServer::text_layer_edit,
    )])
}

/// Applique `op` à `editor` et rend le calque créé, s'il y en a un.
///
/// # Errors
///
/// Ce que le domaine refuse de l'opération ; rien n'est alors écrit.
fn apply(editor: &mut Editor, op: Op) -> Result<Option<LayerId>, Error> {
    match op {
        Op::Create(track, draft) => write::create(editor, &track, draft).map(Some),
        Op::Update(layer, changes) => write::update(editor, layer, changes).map(|()| None),
        Op::Delete(layer) => write::delete(editor, layer).map(|()| None),
    }
}

impl SvarogServer {
    /// `text_layer_edit` : une opération sur un calque texte, défaisable.
    fn text_layer_edit(
        &self,
        Parameters(params): Parameters<TextLayerParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        if let TextLayerParams::Batch(batch) = params {
            let ops = batch.ranked()?;
            let mut service = self.project()?;
            // `snap` se résout avant la commande (`snap.rs`).
            let (ops, snapped) = snap::placed_all(&mut service, ops)?;
            let done = batch::play(&mut service, ops)?;
            return Ok(answer(&done, snapped));
        }
        let op = params.op()?;
        let mut service = self.project()?;
        let (op, snapped) = snap::placed(&mut service, op)?;
        let done = service
            .command(|editor| {
                let created = apply(editor, op)?;
                Ok(Done::new(created.into_iter().collect(), editor))
            })
            .map_err(ToolError::from)?;
        Ok(answer(&done, snapped.into_iter().collect()))
    }
}

/// La réponse : celle de `report`, et `snapped` si l'appel aimantait.
fn answer(done: &Done, snapped: Vec<Value>) -> CallToolResult {
    let mut answer = report(done);
    if !snapped.is_empty() {
        answer["snapped"] = Value::Array(snapped);
    }
    CallToolResult::structured(answer)
}
