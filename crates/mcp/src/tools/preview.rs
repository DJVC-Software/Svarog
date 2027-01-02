//! L'outil `preview` (ADR 0007 § Nommage) : l'agent veut voir, et choisit
//! combien regarder. L'op `frame` donne l'image d'un instant (SV-149) ;
//! l'op `play`, le montage entier rendu pour être lu, image et son
//! (SV-366, `play.rs`) ; `sheet`, la planche d'un intervalle, viendra avec
//! SV-150 sous le même nom d'outil.
//!
//! **Ce qu'on voit.** Sur la timeline, la trame composée — calques,
//! fondus, composition compris —, telle que le rendu la produira
//! ([`FramePreview`](svarog_render::FramePreview), SV-082), calée sur la
//! trame qui contient l'instant ; sur un média, son image, sans montage,
//! calée de même sur la trame de sa source (`medium.rs`,
//! [`FrameSource`](svarog_media::FrameSource)). L'image part en bloc image
//! à côté de l'objet de réponse (`report.rs`), WebP à la meilleure qualité
//! qui tienne sous les 256 Kio de l'ADR 0007, PNG si le ffmpeg du poste
//! n'écrit pas le WebP ([`FrameEncoder`](svarog_render::FrameEncoder)) ;
//! une image qui ne tient pas sous le plafond est refusée par
//! `response_too_large`, jamais tronquée.
//!
//! **Le verrou du projet n'est tenu que le temps d'une copie**
//! (`sight.rs`) : la trame se rend hors de lui, sur la réserve bloquante
//! de tokio. Un appel d'une autre session aboutit pendant qu'une image se
//! rend.
//!
//! **Une image à la fois, sur tout le serveur** ([`turns`]). Le verrou
//! relâché, rien ne bornait plus le nombre d'images en vol : la fenêtre
//! qui en demande une à chaque mouvement de la tête de lecture lançait
//! autant de chaînes de processus ffmpeg, qui prenaient au rendu et aux
//! appels de l'agent les cœurs qu'aucun verrou ne leur retenait — et, en
//! `large` sur une source 4K, une trame RGBA de 33 177 600 octets
//! chacune. Le tour se prend après les refus, qui n'attendent donc aucune
//! image, et se rend quand l'image est faite.
//!
//! **Le projet avant le moteur.** Sans projet ouvert, pour un média
//! inconnu, sans image ou regardé hors de sa durée, l'appel est refusé
//! avant que le moteur ne naisse : le premier appel qui le construit
//! cherche ffmpeg et sonde le poste, des secondes qu'un refus n'a pas à
//! payer. Le moteur est celui du rendu
//! ([`RenderEngine::preview`](crate::RenderEngine::preview)), et le premier
//! des deux qui le demande le paie pour l'autre.
//!
//! **Ce que l'outil ne fait pas.** Aucun cache de trames : chaque appel
//! rend, et le cache LRU de SV-181 est hors de ce ticket. Aucune planche
//! (SV-150). Aucun proxy pour un média seul (`sight.rs` dit pourquoi).

use std::future::Future;
use std::pin::Pin;
use std::sync::Arc;

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::{CallToolResult, ErrorData};
use svarog_project::LanguageTag;
use tokio::sync::Semaphore;

use crate::error::{ToolError, ToolFailure};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;

use self::params::{PreviewParams, Wanted};
use self::sight::Sight;

mod medium;
mod params;
mod play;
mod report;
mod sight;
// La couverture de `render_start` y écrit son PNG (SV-488).
pub(super) mod still;
#[cfg(test)]
mod tests;

const PREVIEW: &str = "preview";

/// Combien d'images se rendent à la fois sur tout le serveur.
///
/// Une, comme les rendus (`cmd/svarog-mcp/src/render.rs`) : une image
/// tient une chaîne de processus ffmpeg qui décode sur les cœurs du poste,
/// et borner les images borne ce qu'elles en prennent aux appels de
/// l'agent. Une image qui attend son tour n'a encore rien lancé.
const AT_ONCE: usize = 1;

// Des faits, pas des conseils : ce que l'image montre, ce qu'elle pèse, et
// ce que le premier appel coûte.
const DESCRIPTION: &str = "Montre une image, op frame : la trame de la timeline du projet \
    ouvert à l'instant at, telle que le rendu la produira, calques et fondus compris ; ou, si \
    media_id nomme un média du projet, l'image de ce média seul, sans montage. Dans les deux \
    cas, la trame qui contient at, sur la grille de la timeline ou sur celle du média. size : \
    small (défaut), medium ou large, soit 480, 960 ou 1280 pixels de large sur la timeline, la \
    hauteur au rapport du cadre du projet, et 320 pixels de large, 540 de haut ou sa résolution \
    sur un média ; un cadre ou une source plus petits ne sont jamais agrandis. L'image part en \
    bloc image, WebP sous 256 Kio à la meilleure qualité qui tienne, PNG si le ffmpeg du \
    serveur n'écrit pas le WebP. La réponse dit media_id, null pour la timeline, l'instant de \
    la trame, ses dimensions rendues, le format, la qualité, et read, proxy ou source, le \
    fichier qui a répondu. Une image se rend à la fois sur le serveur. Le premier appel cherche \
    ffmpeg et sonde le poste, ce qui peut prendre plusieurs secondes. Refusé si aucun projet \
    n'est ouvert, par range_outside_timeline hors de la timeline, par instant_outside_media \
    hors de la durée d'un média, par unsupported sur un média sans image, par \
    media_unknown_media pour un média inconnu, par no_ffmpeg si ffmpeg manque, et par \
    response_too_large si l'image ne tient pas sous 256 Kio. Op play, from optionnel (l'instant \
    d'où lire, le début par défaut) : le montage entier du projet ouvert rendu pour être lu, \
    H.264 et AAC légers, dans le répertoire <projet>.svarog.d/playback/ sous des noms tirés de \
    leur contenu. L'image se rend par morceaux de deux secondes au plus, calés sur les coupes, \
    et le son d'un seul tenant : une retouche de l'image ne rend que les morceaux qu'elle \
    touche, un geste qui ne change que le son ne rend que le son. Le morceau qui contient from \
    se rend le premier, puis le son, les morceaux qui suivent, et ceux d'avant. Rend la durée, \
    les dimensions, sound (file, ready) et pieces, les morceaux dans l'ordre du montage (file, \
    start, end, ready), qui se lisent bout à bout sous le son ; status ready quand tout est \
    rendu, sans rien rendre si ce montage l'a déjà été, sinon status rendering et percent, la \
    part des fichiers déjà rendus, les rendus passant par la file de render_start : rappelez \
    play pour le suivre. Refusé si aucun projet n'est ouvert, par invalid_time, si ffmpeg \
    manque, ou par le refus du rendu. Op frame avec output, un chemin absolu sous une \
    racine ou le dossier temporaire du serveur : la trame de la timeline au cadre entier du projet, écrite en PNG à ce chemin, sans \
    bloc image ; la réponse dit output. Refusé avec media_id, et par image_unwritable si le \
    fichier ne s'écrit pas. Op frame avec subtitle_language, avec ou sans output : les \
    sous-titres que le projet attache à cette langue, comme pour render_start ; incrustés, la \
    trame les porte comme l'export, karaoké compris ; livrés à côté, elle n'en porte rien. \
    Refusé avec media_id, et par unknown_subtitles si le projet n'attache rien à cette \
    langue. Op frame ou play avec block, le media_id d'un bloc imbriqué : le contenu du bloc \
    à la place de la timeline, depuis zéro, tel que timeline_inspect {block} le lit, et non \
    son pré-rendu ; la réponse de frame dit block. Refusé avec media_id ou \
    subtitle_language, et par not_a_block sur un média qui n'est pas un bloc.";

/// La route du domaine `preview` : un seul outil, composé.
///
/// # Errors
///
/// [`SchemaError`] si le schéma de ses paramètres ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![ToolRoute::new(
        described_tool::<PreviewParams>(PREVIEW, DESCRIPTION)?,
        SvarogServer::preview,
    )])
}

/// Les tours de l'aperçu d'un serveur neuf, que toutes ses sessions se
/// partagent : [`AT_ONCE`] images à la fois.
pub(crate) fn turns() -> Arc<Semaphore> {
    Arc::new(Semaphore::new(AT_ONCE))
}

pub(crate) use self::play::Reels;

/// Ce que rend l'outil, asynchrone.
///
/// Un futur boxé et non un `async fn` : l'adaptateur asynchrone de `rmcp`
/// exige un `Pin<Box<dyn Future>>`, pas un `impl Future` opaque.
type Answer<'a> = Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

impl SvarogServer {
    /// `preview` : l'image d'un instant, de la timeline ou d'un média.
    fn preview(&self, Parameters(params): Parameters<PreviewParams>) -> Answer<'_> {
        Box::pin(async move {
            let frame = match params {
                PreviewParams::Frame(frame) => frame,
                PreviewParams::Play(play) => return self.play(&play).await,
            };
            let wanted = frame.wanted()?;
            let language = frame.subtitle_language()?;
            if let Some(output) = frame.output(self.roots())? {
                return self.still(wanted, language.as_ref(), output).await;
            }
            let sight = self.sight(wanted, language.as_ref())?;
            let preview = self.renders().preview().await.map_err(ToolError::from)?;
            let turn = self
                .previews()
                .acquire_owned()
                .await
                .map_err(|_| closed())?;
            let seen = off_the_executor(move || {
                // Le tour se rend quand l'image est faite, sur le fil qui
                // la fait.
                let _turn = turn;
                sight.seen(&preview, wanted.size)
            })
            .await?;
            Ok(report::answer(wanted.source, &seen))
        })
    }

    /// Ce que l'appel regarde, copié sous le verrou du projet, et les
    /// sous-titres de `language` que l'image porte.
    ///
    /// La garde meurt avec cet appel, avant tout `await` : la copie est
    /// tout ce que le verrou couvre, et tenue au travers d'un `await`, la
    /// garde rendrait le futur non `Send`, qui ne compilerait pas.
    fn sight(&self, wanted: Wanted, language: Option<&LanguageTag>) -> Result<Sight, ToolFailure> {
        let service = self.project()?;
        let mut sight = Sight::taken(&service, wanted, language)?;
        // L'aperçu d'un clip stabilisé l'est dès que son analyse est là
        // (SV-522).
        if let Sight::Timeline { media, .. } = &mut sight {
            **media = self.steadied(&service, false);
        }
        Ok(sight)
    }
}

/// Les tours sont fermés : rien ne ferme le sémaphore de [`turns`], si
/// bien que seul un serveur à réparer en arrive là (ADR 0007, `-32603`).
pub(super) fn closed() -> ToolFailure {
    ToolFailure::Broken(ErrorData::internal_error(
        "les tours de l'aperçu sont fermés",
        None,
    ))
}
