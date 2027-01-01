//! `timeline_edit` : les vingt-quatre opérations par lesquelles l'agent change
//! la timeline, et le lot qui en joue plusieurs en un pas (SV-403,
//! `batch.rs`).
//!
//! Un appel, une opération, que `op` nomme — ou un lot d'opérations, tout
//! ou rien. Ce qui est refusé n'écrit rien
//! — le domaine ne garde rien d'une opération refusée, et l'historique non
//! plus —, et ce qui est fait est défaisable : chaque opération passe par
//! [`ProjectService::command`](svarog_project::ProjectService::command),
//! qui la porte à l'historique et pose la sauvegarde automatique.
//!
//! **Le catalogue des médias se lit avant l'opération.** Rogner, déplacer
//! et glisser bornent la source d'un clip par la durée de son média, que la
//! timeline ne garde pas : elle reçoit un catalogue. Il est lu sur l'index
//! du projet — le même que `media_list` — juste avant, parce que la
//! commande, elle, prête l'éditeur en écriture.
//!
//! **Un écart se garde de ce que l'appelant a lu** (SV-273, `stale.rs`).
//! `trim`, `slip` et `slide` déplacent d'un écart relatif ; calculé sur
//! un clip qu'une autre session a changé depuis, il écrirait faux sans
//! refus. `seen` dit ce que l'appelant a lu du clip et de son groupe de
//! liens, et la garde les compare sous la même prise du verrou que la
//! commande.
//!
//! **Ce que l'outil ne fait pas.** Il ne défait ni ne refait : ce sont deux
//! outils à eux, `timeline_undo` et `timeline_redo` (`history.rs`), qui
//! rendent le nom de chaque opération parcourue — celui que `op` porte
//! ici ; il ne touche ni aux calques texte, qui ont leur outil,
//! `text_layer_edit` (`tools/text_layer.rs`), ni au son (SV-146). Il ne
//! rend pas l'état après l'opération : `timeline_inspect`
//! le lit, et le répéter à chaque écriture coûterait des tokens pour ce que
//! l'agent vient d'écrire.
//!
//! **Il pose et retire un fondu, mais n'en garantit pas le rendu**
//! (SV-264, `fade.rs`). Deux états que le domaine accepte, le compilateur
//! les refuse : une transition plus courte qu'une trame de la cadence de
//! sortie, et un clip sans le matériau de source que sa moitié d'emprise
//! réclame. La frontière ne juge ni l'un ni l'autre, et aucun des deux ne
//! remonte ici : ils remontent en rendu échoué, lu par `render_status`.

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::Value;
use svarog_timeline::{Editor, Error, MediaCatalog};

use crate::error::adapter::INVALID_PARAMS;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

use self::params::{Edit, EditParams, Op, Ranked};
// La nature d'une piste à la frontière, que `project_new` lit aussi pour
// les pistes qu'il pose (SV-430).
pub(in crate::tools) use self::params::{
    MAX_OPS, TrackKindParams, TransitionKindParams, failed, nested, too_large,
};
use self::report::{Created, Done, report};

mod added;
mod bars;
mod batch;
mod fade;
mod follow;
mod gesture;
mod import;
mod link;
mod lut;
mod marker;
mod params;
mod place;
mod report;
mod scrap;
mod setting;
mod sfx;
mod shift;
mod snap;
mod stale;
mod steadying;
#[cfg(test)]
mod tests;

/// Le nom de l'outil (ADR 0007, `domaine_action`).
pub(super) const EDIT: &str = "timeline_edit";

/// Ce que l'agent lit du catalogue avant d'appeler.
pub(super) const EDIT_DESCRIPTION: &str = "Change la timeline du projet ouvert : une opération par appel, que le champ op nomme. Pose \
     un clip (insert, overwrite), coupe une piste ou toutes (split, à un instant ou à une liste d'instants en un pas, split_all), rogne une borne \
     (trim), déplace (move, slip, slide), retire (ripple_delete, lift, extract) ou une sélection \
     de clips en un pas (ripple_delete_clips, lift_clips), ajoute ou retire une piste (add_track, \
     remove_track), pose ou retire un fondu sur une coupe (set_transition, remove_transition), \
     règle une piste (set_track : nom, muette, verrouillée, volume, solo, pan, duck, synthetic, guide, plusieurs \
     champs en un pas) ou un clip (set_clip : actif, vitesse…, un seul champ par appel), lie ou délie des clips (link, unlink), pose ou retire \
     un marqueur (set_marker, remove_marker), pose un bruitage de la \
     bibliothèque par son nom (add_sfx). \
     set_track guide: true fait d'une piste audio une piste guide, un son tendance posé plus tard \
     dans l'application : entendu en lecture, jamais rendu (ni export, ni variante, ni stem, ni \
     master) ; timeline_inspect en donne guide_passage, le passage à y choisir. \
     batch joue ops, plusieurs opérations écrites comme des appels seuls, dans l'ordre, tout \
     ou rien, en un seul pas d'historique : un refus au rang k n'écrit rien (batch_failed). \
     Pour écrire moins : une piste se désigne par track_id ou par son nom exact, track (« Voix »), \
     résolu quand l'opération se joue — une piste ajoutée plus tôt dans le lot se nomme ; \
     source.path pose un fichier sans media_import (importé au passage, une fois par chemin), ou \
     une suite d'images par son motif …/frames/%05d.png ou son dossier, à la cadence de la timeline ; \
     source sans duration joue tout le média depuis start (zéro par défaut), arrondi à la \
     trame d'en dessous ; insert et overwrite prennent volume, fade_in et fade_out, comme \
     set_clip, pour régler le son du clip à la pose ; un temps s'écrit « num/den », « HH:MM:SS.mmm » ou en secondes \
     décimales en chaîne (« 1.48 »). \
     snap (beat, bar ou drop) pose le at d'insert, overwrite, split ou move sur le temps, la mesure \
     ou le drop le plus proche de la musique (la piste guide s'il y en a une, sinon les pistes Musique, ou music_clip_id), à une demi-période \
     au plus ; la réponse le dit dans snapped (at, moved, missed si rien n'a bougé). \
     snap frame arrondit à la trame la plus proche chaque temps hors trame d'insert, overwrite \
     (at, source.start, source.duration, freeze), split, move et set_marker, au lieu du refus \
     off_frame ; snapped dit l'écart le plus grand appliqué (max_offset), par rang. \
     Rend les identifiants créés, la durée après l'opération et le rang de \
     l'historique. Toute position, borne, durée ou écart de clip est un multiple de la durée \
     d'une trame, que la cadence du projet donne : une telle borne entre deux trames est refusée \
     (code off_frame), et le refus porte la trame qui la contient. La durée d'un fondu \
     (set_transition) fait exception : elle est acceptée hors trame. \
     trim, slip et slide prennent seen, la position, la duration et la source (start, duration) \
     que l'appelant a lues du clip dans timeline_inspect, en num/den, et dans links celles des \
     autres clips de son groupe de liens : si le clip ou son groupe a changé depuis, l'appel est \
     refusé par stale_clip sans rien écrire, et details.found et details.links les portent tels \
     qu'ils sont. \
     Une écriture ferme ce qui pouvait se refaire : après elle, timeline_redo n'a \
     plus rien. Un refus n'écrit rien. Refusé si aucun projet n'est ouvert.";

/// La route de l'outil.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres ne se génère pas.
pub(super) fn route() -> Result<ToolRoute<SvarogServer>, SchemaError> {
    Ok(ToolRoute::new(
        described_tool::<EditParams>(EDIT, EDIT_DESCRIPTION)?,
        SvarogServer::timeline_edit,
    ))
}

/// Applique `op` à `editor` et rend ce qu'elle a créé.
///
/// # Errors
///
/// Ce que le domaine refuse de l'opération ; rien n'est alors écrit.
fn apply(editor: &mut Editor, catalog: &MediaCatalog, op: Op) -> Result<Created, Error> {
    match op {
        Op::Insert(pending, track, all) => place::insert(editor, catalog, &pending, (&track, all)),
        Op::Overwrite(pending, track) => place::overwrite(editor, catalog, &pending, &track),
        Op::Split(track, ats) => place::split(editor, &track, ats),
        Op::Trim(clip, trim, _) => place::trim(editor, catalog, clip, trim),
        Op::Move(clip, track, at) => shift::move_clip(editor, catalog, clip, (&track, at)),
        Op::Slip(clip, delta, _) => shift::slip(editor, catalog, clip, delta),
        Op::Slide(clip, delta, _) => shift::slide(editor, catalog, clip, delta),
        Op::RippleDelete(track, clip) => scrap::ripple_delete(editor, &track, clip),
        Op::Lift(track, range) => scrap::lift(editor, &track, range),
        Op::Extract(range) => scrap::extract(editor, range),
        Op::AddTrack(kind, name) => scrap::add_track(editor, kind, name),
        Op::RemoveTrack(track) => scrap::remove_track(editor, &track),
        Op::SetTransition(cut, transition) => fade::set(editor, &cut, transition),
        Op::RemoveTransition(cut) => fade::remove(editor, &cut),
        Op::SetTrack(track, settings) => setting::set_track(editor, &track, settings),
        Op::SetClip(clip, setting) => setting::set_clip(editor, clip, setting),
        Op::Link(clips) => link::link(editor, &clips),
        Op::Unlink(clip) => link::unlink(editor, clip),
        Op::SetMarker(pending) => marker::set(editor, pending),
        Op::RemoveMarker(id) => Ok(marker::remove(editor, id)),
        Op::Gesture(played) => gesture::apply(editor, played),
        // `snap.rs` les résout toutes avant la commande ; une qui resterait
        // se poserait où l'appel l'a écrite.
        Op::Snapped(op, _) => apply(editor, catalog, *op),
    }
}

impl SvarogServer {
    /// `timeline_edit` sur des arguments qu'un autre outil écrit : la pose
    /// de `media_import` (SV-474), par le même chemin que l'appel.
    ///
    /// # Errors
    ///
    /// `invalid_params` si `arguments` sort du schéma ; ceux de l'outil.
    pub(in crate::tools) fn edit_on_behalf(
        &self,
        arguments: Value,
    ) -> Result<CallToolResult, ToolFailure> {
        let params: EditParams = serde_json::from_value(arguments).map_err(|why| {
            tool_error(
                INVALID_PARAMS,
                format!("pose : paramètres hors schéma : {why}"),
            )
        })?;
        self.timeline_edit(Parameters(params))
    }

    /// `timeline_edit` : une opération de montage, ou un lot, défaisable.
    fn timeline_edit(
        &self,
        Parameters(mut params): Parameters<EditParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        // Un chemin s'importe avant la lecture, qui ne voit ensuite qu'un
        // `media_id` (`params/imports.rs`) ; sans chemin, une forme fausse
        // est refusée avant de prendre le projet, comme avant SV-430.
        // `add_sfx` choisit son fichier, puis se lit comme un `overwrite`,
        // seul ou dans un lot (`sfx.rs`).
        params = self.sfx_rewritten(params)?;
        let mut held = None;
        if params.has_paths() {
            let mut service = self.project()?;
            import::paths(&mut params, &mut service, self.roots())?;
            held = Some(service);
        }
        let edit = params.edit()?;
        if let Some(answer) = self.steady_cancelled(&edit)? {
            return Ok(answer);
        }
        let retry = steadying::steadies(&edit);
        let mut service = match held {
            Some(service) => service,
            None => self.project()?,
        };
        // `pulse.at: "bars"` lit l'analyse avant la commande (`bars.rs`).
        let edit = bars::resolved(&mut service, edit)?;
        // `transform.follow` lit son suivi avant la commande (`follow.rs`).
        let (edit, followed) = follow::resolved(&service, edit, self.roots())?;
        // `snap` aussi, et ce qu'il a fait part dans la réponse (`snap.rs`).
        let (edit, snapped) = snap::resolved(&mut service, edit)?;
        // Une LUT se lit et se juge avant la commande (`lut.rs`).
        let edit = lut::checked(edit, self.roots())?;
        // La garde de `seen` et la commande sous la même garde du verrou
        // (`stale.rs`).
        self.judged(&service, &edit)?;
        // Avant la commande : elle prête l'éditeur en écriture, et l'index
        // vit à côté de lui dans le même service.
        let catalog = service.media().index().catalog();
        let done = match edit {
            Edit::One(op) => service
                .command(|editor| {
                    let created = apply(editor, &catalog, op)?;
                    Ok(Done::new(created, editor))
                })
                .map_err(ToolError::from)?,
            Edit::Batch(ops) => play_batch(&mut service, &catalog, ops)?,
        };
        // Un réglage de la stabilisation lance l'analyse (`steadying.rs`).
        if retry {
            self.steady_again(&service);
        }
        Ok(CallToolResult::structured(told(
            report(&done),
            snapped,
            followed,
        )))
    }
}

/// `answer`, avec ce que `snap` et `follow` ont fait, s'ils ont fait
/// quelque chose.
fn told(mut answer: Value, snapped: Vec<Value>, followed: Vec<Value>) -> Value {
    if !snapped.is_empty() {
        answer["snapped"] = Value::Array(snapped);
    }
    if !followed.is_empty() {
        answer["followed"] = Value::Array(followed);
    }
    answer
}

/// Joue le lot `ops` par la commande de `service`, et nomme le rang d'un
/// refus du domaine.
///
/// Le rang ne traverse pas la commande, qui ne connaît que le refus du
/// domaine : il est gardé à côté, avec ce refus, pour envelopper ce dernier
/// directement plutôt que sous le `command` du service.
///
/// # Errors
///
/// `batch_failed` sur le refus d'une opération ; ce que le service refuse
/// d'autre — la sauvegarde automatique — tel quel.
fn play_batch(
    service: &mut svarog_project::ProjectService,
    catalog: &MediaCatalog,
    ops: Vec<Ranked>,
) -> Result<Done, ToolError> {
    let names: Vec<String> = ops.iter().map(|ranked| ranked.name.clone()).collect();
    let mut refused = None;
    let done = service.command(|editor| {
        let created = batch::play(editor, catalog, ops).map_err(|refusal| {
            refused = Some((refusal.index, refusal.source.clone()));
            refusal.source
        })?;
        Ok(Done::new(created, editor))
    });
    done.map_err(|why| match refused {
        Some((index, source)) => {
            let name = names.get(index).map_or("", String::as_str);
            failed(index, name, &ToolError::from(source))
        }
        None => ToolError::from(why),
    })
}
