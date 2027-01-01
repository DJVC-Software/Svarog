//! Les outils publiés, un module par domaine (ADR 0007).
//!
//! Un outil est une frontière, pas une logique : il valide ce que le schéma
//! ne sait pas dire — la forme d'une fraction, d'un temps, d'un
//! identifiant —, appelle un service, et rend ce que le service a dit
//! (docs/INGENIERIE.md § 2.6). Ce qu'il refuse est une
//! [`ToolError`](crate::ToolError) ; l'état du projet se lit en ressource
//! (SV-156), pas dans chaque réponse.

use rmcp::handler::server::router::tool::ToolRouter;

use crate::schema::SchemaError;
use crate::server::SvarogServer;

// Ce que la ressource du projet (SV-156) emprunte aux outils, pour dire le
// rang et les médias dans les mots que leurs réponses emploient déjà.
pub(crate) use self::media::catalog;
pub(crate) use self::timeline::rank;
// Les tours de l'aperçu, que le serveur porte pour toutes ses sessions
// (SV-149) : une image à la fois.
pub(crate) use self::preview::Reels;
pub(crate) use self::preview::turns as preview_turns;

// Ce qui se joue hors de l'exécuteur : la parole et l'aperçu bloquent
// leur fil le temps d'un service distant ou d'un processus.
mod blocking;
mod ids;
// La grammaire des étiquettes de langue aux frontières (ADR 0007) : les
// deux outils des sous-titres et `render_start` désignent une piste par
// sa langue, et par la même lecture.
mod language;
// Le son du projet (SV-475) : le master, sa cible de sonie et son plafond.
mod audio;
mod media;
mod nesting;
// Le jugement d'un chemin contre les racines autorisées (SV-164) : la seule
// porte par laquelle un chemin écrit par l'agent atteint un service.
mod paths;
// Voir : l'image d'un instant de la timeline ou d'un média (SV-149).
mod preview;
mod project;
mod render;
// L'aimant de la musique (SV-452) : `timeline_edit` et `text_layer_edit`
// posent une position sur un temps, une mesure ou un drop.
mod rhythm;
// La synthèse vocale (SV-148) : un moteur construit au premier appel, une
// voix rangée à côté du projet et importée comme un média.
mod speech;
mod steady;
mod subtitles;
mod text_layer;
// La grammaire du temps aux frontières (ADR 0007) : les outils des domaines
// `timeline` et `text_layer` la lisent et l'écrivent, ceux de `project` n'en
// ont pas.
mod time;
mod timeline;
// Une piste désignée par son identifiant ou son nom (SV-430) : les outils
// de `timeline` et de `text_layer` la lisent par la même règle.
mod tracks;
// Le temps de chaque mot dit (SV-451) : `media_analyze` le rend,
// `subtitles_set` l'écrit, par le même chemin.
mod words;

/// Le routeur peuplé de tous les outils du serveur.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn router() -> Result<ToolRouter<SvarogServer>, SchemaError> {
    let mut router = ToolRouter::new();
    for route in project::routes()?
        .into_iter()
        .chain(audio::routes()?)
        .chain(media::routes()?)
        .chain(preview::routes()?)
        .chain(render::routes()?)
        .chain(speech::routes()?)
        .chain(subtitles::routes()?)
        .chain(text_layer::routes()?)
        .chain(timeline::routes()?)
    {
        router = router.with_route(route);
    }
    Ok(router)
}
