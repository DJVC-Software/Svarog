//! Les quatre outils du domaine `timeline` : `timeline_inspect`, l'état
//! que l'agent lit avant d'agir, `timeline_edit`, les vingt-trois opérations par
//! lesquelles il le change (`edit.rs`), et `timeline_undo` /
//! `timeline_redo`, les deux sens de l'historique qu'elles écrivent
//! (`history.rs`).
//!
//! Le premier outil du domaine `timeline` (ADR 0007). Une lecture, sans
//! effet : deux appels sur le même état rendent la même réponse. Elle porte
//! un résumé en tête — durée totale, cadence et résolution, rang
//! d'historique (`rank.rs`), et par piste son état et ce que le filtre
//! retient —, puis les clips, les calques, les transitions et les
//! marqueurs, dans cet ordre, découpés en pages.
//!
//! **Pourquoi une suite plate et non un arbre par piste.** Une réponse
//! d'outil tient en 64 Kio, et une piste de dix mille clips n'y tient pas :
//! il faut donc une seule liste ordonnée à découper, et un curseur qui
//! désigne un rang dedans. Les quatre listes de la réponse sont la même
//! suite, séparée par nature pour que l'agent n'ait pas à lire une
//! étiquette sur chaque élément. Une page peut donc finir au milieu des
//! clips d'une piste, et une autre ne porter que des marqueurs.
//!
//! **Ce qui n'en est pas.** Les régions ne sont pas du ticket. Les chemins
//! non plus : la timeline n'en connaît aucun, un clip nomme son média par
//! identifiant (`media_id`), et c'est `media_info` (SV-142) qui dira le
//! reste. Rien de ce que rend cet outil ne touche le disque.

use std::future::Future;
use std::pin::Pin;

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::{Map, Value, json};
use svarog_timeline::{Editor, Error, Timeline};

use crate::error::{ToolError, ToolFailure};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

use self::edit::route as edit_route;
use self::entries::sequence;
use self::params::{InspectParams, Mode, Query};
use self::rank::Rank;

pub(super) use self::edit::{
    MAX_OPS, TrackKindParams, TransitionKindParams, failed, nested, too_large,
};
pub(super) use self::params::RangeParams;

mod chapters;
mod checks;
mod cursor;
mod edit;
mod entries;
mod history;
mod items;
mod params;
mod rank;
mod render;
#[cfg(test)]
mod tests;

const INSPECT: &str = "timeline_inspect";

const INSPECT_DESCRIPTION: &str = "Lit la timeline du projet ouvert : durée totale et nombre de \
    clips par piste en résumé, puis les clips, les calques, les transitions et les marqueurs, \
    paginés. Chaque temps est rendu deux fois, en fraction « num/den » à recopier et en \
    « HH:MM:SS.mmm » à lire. Une piste guide (SV-485) porte guide: true et guide_passage : \
    l'instant de son son à choisir dans l'application (at, shown en m:ss.d, says, la phrase à \
    redire) ; elle ne compte pas au contrôle du mix. Une piste se lit par track_id ou par son nom exact, track. Avec \
    chapters, la liste des chapitres YouTube des marqueurs nommés à la place de la page. Avec \
    checks, le contrôle du mix à la place de la page : voix qui se chevauchent, blancs du \
    dialogue, musique pas assez baissée sous la voix, bruitages loin de leur marqueur, sonie \
    intégrée et crêtes vraies du son rendu ; une piste de son est une voix, une musique ou des \
    bruitages par son ducking, sinon par le début de son nom (Voix…, Musique…, Bruitages…). \
    Avec checks et network, en plus les conseils avant de publier pour ce réseau (advice) : \
    des conseils tirés du consensus de 2026, jamais des règles officielles ; et la prévision \
    du brouillon d'après les posts de l'utilisateur sur ce réseau (forecast), quand Diffusion \
    en a analysé au moins 30 terminés : ce qu'un post comme ce montage va avec, 8 fois sur 10, \
    rapporté à l'ordinaire du compte, et les leviers du montage au moins probables. Une \
    corrélation, jamais une promesse : le montage n'explique qu'une partie des vues. \
    Refusé si aucun projet n'est ouvert.";

/// Les routes du domaine `timeline`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<InspectParams>(INSPECT, INSPECT_DESCRIPTION)?,
            SvarogServer::timeline_inspect,
        ),
        edit_route()?,
    ]
    .into_iter()
    .chain(history::routes()?)
    .collect())
}

/// Les quatre champs du rang d'historique de `editor`, sous les noms que
/// le résumé de `timeline_inspect` leur donne : la ressource du projet
/// (SV-156) les porte tels quels, pour qu'un client lise le même rang par
/// l'une ou par l'autre.
pub(crate) fn rank(editor: &Editor) -> Map<String, Value> {
    let mut fields = Map::new();
    Rank::of(editor).write(&mut fields);
    fields
}

/// La page que `query` demande de la timeline, `rank` au résumé.
///
/// Séparée de l'outil pour être mesurée sur une timeline de référence sans
/// projet ni serveur : le critère du ticket est une taille de réponse, et
/// elle se pèse ici, rang compris.
///
/// # Errors
///
/// `unknown_track` si la piste nommée n'existe pas ; `invalid_cursor` si le
/// curseur ne vient pas de cet état ; `response_too_large` si la page pèse
/// plus que le budget.
fn inspect(timeline: &Timeline, rank: &Rank, query: &Query) -> Result<Value, ToolError> {
    if let Some(track) = query.filter.track
        && timeline.track(track).is_none()
    {
        return Err(Error::UnknownTrack { track }.into());
    }
    let entries = sequence(timeline, &query.filter);
    let fingerprint = cursor::fingerprint(timeline, &entries);
    let offset = match &query.cursor {
        Some(cursor) => cursor::decode(cursor, fingerprint, entries.len())?,
        None => 0,
    };
    let end = offset.saturating_add(query.limit).min(entries.len());
    let mut fields = render::summary(timeline, &query.filter, &entries);
    rank.write(&mut fields);
    fields.append(&mut render::listed(timeline, &entries[offset..end])?);
    // Nul sur la dernière page : c'est ainsi que l'agent sait qu'il a tout
    // lu, et qu'il ne rappelle pas l'outil pour une page vide.
    let next = (end < entries.len()).then(|| cursor::encode(fingerprint, end));
    fields.insert("next_cursor".to_owned(), json!(next));
    render::measured(fields)
}

/// La réponse d'un outil asynchrone.
type Answer<'a> = Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

impl SvarogServer {
    /// `timeline_inspect` : une page de l'état du projet ouvert, ses
    /// chapitres, ou le contrôle de son mix — le seul des trois qui
    /// attende, le temps de rendre le son.
    fn timeline_inspect(&self, Parameters(params): Parameters<InspectParams>) -> Answer<'_> {
        Box::pin(async move {
            match params.mode()? {
                Mode::Checks(thresholds, aim, guard) => self.checks(thresholds, aim, guard).await,
                Mode::Chapters => {
                    let service = self.project()?;
                    let editor = service.editor().map_err(ToolError::from)?;
                    Ok(CallToolResult::structured(chapters::answer(
                        editor.timeline(),
                    )?))
                }
                Mode::Page => self.page(params),
            }
        })
    }

    /// Une page de l'état du projet ouvert.
    fn page(&self, params: InspectParams) -> Result<CallToolResult, ToolFailure> {
        let mut query = params.query()?;
        let service = self.project()?;
        // C'est le service qui dit qu'aucun projet n'est ouvert
        // (`no_project`) : l'adaptateur n'a rien à redire de l'état.
        let editor = service.editor().map_err(ToolError::from)?;
        // Le contenu d'un bloc se lit sous le rang du projet (SV-526) :
        // c'est dans son historique qu'un geste du bloc fait un pas.
        let inside = match query.block {
            Some(block) => Some(service.block_timeline(block).map_err(ToolError::from)?),
            None => None,
        };
        let timeline = inside.as_ref().unwrap_or_else(|| editor.timeline());
        query.resolve(timeline)?;
        let page = inspect(timeline, &Rank::of(editor), &query)?;
        Ok(CallToolResult::structured(page))
    }
}
