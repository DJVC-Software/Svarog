//! Les trois outils du rendu : `render_start`, `render_status`,
//! `render_cancel`.
//!
//! [`RenderQueue`](svarog_render::RenderQueue) fait déjà tout le travail
//! (SV-080) — nommer la tâche, la lancer quand un fil est libre, garder sa
//! progression, son issue et son refus, l'arrêter, oublier les plus
//! anciennes. Ces outils valident ce que le schéma ne sait pas dire,
//! appellent la file, et rendent ce qu'elle a dit.
//!
//! **La file naît au premier `render_start`.** Elle demande le poste
//! entier — chercher ffmpeg, sonder ses encodeurs, lire ses polices — et
//! ce n'est pas ce qu'on met devant `initialize` (`crate::render`).
//! `render_start` accepte donc d'attendre et de refuser par `no_ffmpeg` ;
//! `render_status` et `render_cancel` ne construisent jamais rien. Sur un
//! serveur où rien n'a été soumis, `render_status` rend une liste vide, ce
//! qui est vrai, plutôt que de sonder un poste dont la question ne parle
//! pas.
//!
//! **`render_start` exige un projet ouvert** — c'est sa timeline qu'il
//! rend — et fige son instantané : le rendu porte la timeline telle
//! qu'elle est à l'appel, et l'éditer ensuite ne le change pas.
//!
//! **Deux formes de réponse, une par outil.** `render_status` rend
//! toujours une page, `{ renders, next_cursor }`, même pour un seul rendu
//! nommé ; `render_cancel` rend l'objet du seul rendu qu'il nomme. L'objet
//! d'un rendu est le même des deux côtés (`report.rs`).
//!
//! **La progression se tire, elle ne se pousse pas.** `render_status`
//! émet une notification `notifications/progress` quand l'appel porte un
//! `progressToken`, qu'il nomme un rendu et que la file l'a déjà mesuré :
//! une par interrogation, dans la requête qui l'a demandée (`progress.rs`).
//! Un jeton MCP ne vaut que pour une requête vivante — une tâche de fond
//! lancée par `render_start` adresserait ses blocs à une requête close,
//! que le client de référence jette en silence et que le transport HTTP
//! (SV-166) perdra par construction. La barre de l'inspector avance donc
//! au rythme où l'agent interroge : c'est le prix du triplet
//! lancer/état/arrêter que l'ADR 0007 a choisi pour le rendu.
//!
//! **Ce que ces outils ne publient pas.** `range` : le motif a changé
//! avec SV-081, l'écart non. Il reposait sur une mesure devenue fausse —
//! le compilateur refusait tout intervalle à sa première instruction, et
//! le paramètre n'aurait eu d'autre effet qu'un rendu qui échoue des
//! minutes plus tard. **Le compilateur rend désormais la fenêtre
//! demandée** (`render/src/compile.rs`, `compile/window.rs`). Ce qui
//! manque n'est plus le moteur mais la publication : le schéma de
//! l'intervalle — `Range` est déjà défini dans `$defs` pour la timeline,
//! et le réutiliser ou non est une décision de contrat — et la
//! documentation de l'outil, qui doit **nommer** le refus qu'un
//! intervalle peut lever. Il a déjà son code ici : `range_off_frame`
//! (`crate::error::render`) ; c'est sa grammaire d'intervalle, non son
//! existence, qui reste à écrire. Les sous-titres incrustés se rendent
//! sur un intervalle depuis SV-479. Cela appartient au ticket qui
//! portera `range`, pas à SV-081 (le journal des tickets § SV-081).
//! `audio_tracks` (SV-085) et `loudness` (SV-084) gardent leur motif :
//! aucun type, aucun champ nulle part dans le domaine ; il n'y aurait
//! rien à appeler. `deny_unknown_fields` répond `invalid_params` à qui
//! les envoie, ce qui est la réponse exacte, et l'ADR 0007 § Versionnage
//! rend leur ajout compatible.

use std::future::Future;
use std::pin::Pin;

use rmcp::RoleServer;
use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use rmcp::service::RequestContext;
use serde_json::Value;
use svarog_render::RenderEntry;

use crate::error::adapter::RESPONSE_TOO_LARGE;
use crate::error::{ToolError, ToolFailure, text, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

use self::paging::{Page, StatusParams};
use self::params::{CancelParams, StartParams};

mod cover;
mod job;
mod mute;
mod networks;
mod paging;
mod params;
mod progress;
mod report;
// L'aperçu y prend les sous-titres que le rendu recevrait (SV-455).
pub(super) mod subtitles;
#[cfg(test)]
mod tests;
mod variants;

const START: &str = "render_start";
const STATUS: &str = "render_status";
const CANCEL: &str = "render_cancel";

/// Ce que l'objet d'une réponse pèse au plus (ADR 0007) : 64 Kio d'UTF-8.
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

// Les descriptions sont en français, comme celles des champs, que la doc
// rustdoc donne : l'agent lit un seul schéma, pas deux langues.
const START_DESCRIPTION: &str = "Lance le rendu de la timeline du projet ouvert vers un fichier, \
    et rend son identifiant sans attendre. Chaque appel lance un rendu de plus ; rien n'est \
    dédoublonné. Le rendu porte la timeline telle qu'elle est à cet instant : l'éditer ensuite ne \
    le change pas. Les sous-titres ne viennent que si subtitle_language en nomme une : sans ce \
    paramètre le rendu n'en porte aucun, même si le projet en attache. Le premier appel cherche \
    ffmpeg sur le poste et sonde ses encodeurs, ce qui peut prendre plusieurs secondes. La \
    progression se lit par render_status, seul à émettre des notifications \
    notifications/progress : un progressToken posé sur cet appel-ci n'émet rien. Les préréglages \
    tiktok, reels et shorts exigent un projet en 1080 × 1920, square_1080 en 1080 × 1080 ; un \
    autre cadre est refusé, ou mis en bandes avec letterbox. Une durée ou une taille estimée \
    au-delà de la limite indicative du réseau ajoute warnings à la réponse, sans refuser. mute \
    tait des pistes de ce rendu sans toucher au projet ; variants rend d'autres fichiers à côté, \
    chacun un rendu de la file ; stems écrit un WAV par piste. renders liste chaque fichier et \
    son render_id, stems chaque piste séparée. cover écrit avant la file l'image de at en PNG, \
    <sortie>.cover.png, son title hors de l'interface du réseau ; la réponse dit son output. \
    Refusé si aucun projet n'est ouvert, si ffmpeg \
    manque, si aucune piste n'est attachée à la langue demandée, si une piste de mute n'en \
    désigne pas une seule (unknown_mute_track), si une variante est mal nommée \
    (invalid_variant), si cover.preset n'est pas un modèle de titre (unknown_title_preset) ou \
    si cover.at sort de la timeline (range_outside_timeline).";
const STATUS_DESCRIPTION: &str = "Rend l'état d'un rendu, ou de tous, une page à la fois, de 1 à \
    50 rendus ; 25 par défaut. Un rendu en cours porte sa progression mesurée, un rendu fini son \
    fichier et ses durées, un rendu échoué son refus — sans que l'appel échoue. Émet une \
    notification notifications/progress quand un progressToken accompagne l'appel, qu'un rendu \
    est nommé et qu'il a déjà été mesuré. Ne lance aucun processus. Refusé si l'identifiant est \
    inconnu de la file, ou si limit ou cursor accompagne un render_id.";
const CANCEL_DESCRIPTION: &str = "Demande l'arrêt d'un rendu et rend son état. Un rendu encore en \
    attente s'arrête ici, sans qu'aucun processus ne naisse ; un rendu déjà lancé s'arrête entre \
    deux blocs et rend running en attendant — rappelez render_status pour voir son état final. Un \
    rendu fini ou déjà annulé rend son état, sans refus. Refusé si l'identifiant est inconnu de \
    la file.";

/// Les trois routes du domaine `render`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<StartParams>(START, START_DESCRIPTION)?,
            SvarogServer::render_start,
        ),
        ToolRoute::new(
            described_tool::<StatusParams>(STATUS, STATUS_DESCRIPTION)?,
            SvarogServer::render_status,
        ),
        ToolRoute::new(
            described_tool::<CancelParams>(CANCEL, CANCEL_DESCRIPTION)?,
            SvarogServer::render_cancel,
        ),
    ])
}

/// Ce que rend un outil asynchrone de ce module.
///
/// Un futur boxé et non un `async fn` : l'adaptateur asynchrone de `rmcp`
/// exige un `Pin<Box<dyn Future>>`, pas un `impl Future` opaque.
type Answer<'a> = Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

impl SvarogServer {
    /// `render_start` : la timeline figée, mise en file, et son nom.
    fn render_start(&self, Parameters(params): Parameters<StartParams>) -> Answer<'_> {
        Box::pin(async move {
            // Le chemin, puis la tâche, puis la file : sortie hors racine et
            // projet fermé se refusent sans sonder le poste (sinon
            // `no_ffmpeg` à qui n'a ni racine ni projet), et une session qui
            // ferme le projet pendant la sonde (SV-275) ne change pas la tâche.
            let output = params.output(self.roots())?;
            let language = params.subtitle_language()?;
            let job = self.job(output, language.as_ref())?;
            let warnings = networks::warnings(params.preset.name(), &job)?;
            let jobs = variants::jobs(job, &params.asked())?;
            // Le fichier demandé est toujours le premier (`variants.rs`).
            let cover = match jobs.first() {
                Some((_, main)) => {
                    self.cover(params.cover.as_ref(), main, params.preset.name())
                        .await?
                }
                None => None,
            };
            let queue = self.renders().queue().await.map_err(ToolError::from)?;
            let submitted: Vec<_> = jobs
                .into_iter()
                .map(|(variant, job)| {
                    let id = text(queue.submit(job.clone()));
                    (variant, job, id)
                })
                .collect();
            let mut reply = variants::started(&submitted, &warnings);
            if let Some(cover) = cover {
                reply["cover"] = cover;
            }
            Ok(structured(reply)?)
        })
    }

    /// `render_status` : une page des rendus connus, ou le seul demandé,
    /// et sa progression notifiée au jeton que l'appel porte.
    ///
    /// Le contexte entier, et non `meta` et `peer` côte à côte :
    /// l'extracteur de [`RequestMetaObject`] *déplace* le `_meta` du
    /// contexte, si bien que prendre les deux laisserait au contexte un
    /// `_meta` vide, sans erreur ni avertissement. Il porte de plus le
    /// jeton d'annulation de la requête, que `progress.rs` relit.
    ///
    /// [`RequestMetaObject`]: rmcp::model::RequestMetaObject
    fn render_status(
        &self,
        Parameters(params): Parameters<StatusParams>,
        context: RequestContext<RoleServer>,
    ) -> Answer<'_> {
        Box::pin(async move {
            let page = params.page()?;
            let entries = self.entries(&page)?;
            let measured = progress::measured(&page, &entries);
            let reply = structured(report::page(&entries, &page))?;
            // Avant la réponse : après elle, la requête est close et le
            // jeton ne désigne plus rien à qui livrer.
            progress::notify(&context, measured).await;
            Ok(reply)
        })
    }

    /// `render_cancel` : l'arrêt demandé, et l'état qui en résulte.
    fn render_cancel(
        &self,
        Parameters(params): Parameters<CancelParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        let id = params.id()?;
        let status = self
            .renders()
            .built()
            .and_then(|queue| queue.cancel(id))
            .ok_or_else(|| report::unknown_render(id))?;
        Ok(structured(report::render(&RenderEntry { id, status }))?)
    }

    /// Les rendus que la page demande, dans l'ordre de la file.
    fn entries(&self, page: &Page) -> Result<Vec<RenderEntry>, ToolError> {
        let Some(queue) = self.renders().built() else {
            // Aucune file : rien n'a jamais été soumis, donc aucune
            // ligne à rendre et aucun identifiant connu.
            return page
                .only
                .map_or_else(|| Ok(Vec::new()), |id| Err(report::unknown_render(id)));
        };
        let Some(id) = page.only else {
            return Ok(queue.list());
        };
        queue
            .status(id)
            .map(|status| vec![RenderEntry { id, status }])
            .ok_or_else(|| report::unknown_render(id))
    }
}

/// Le résultat d'un outil, son objet de réponse sous le plafond de
/// l'ADR 0007.
///
/// Troisième écriture de cette fonction dans le crate (`tools/media.rs`,
/// `tools/timeline/render.rs`) : les réunir est un rangement qui touche
/// deux domaines livrés, hors du périmètre de ce ticket.
fn structured(value: Value) -> Result<CallToolResult, ToolError> {
    let bytes = value.to_string().len();
    if bytes > MAX_RESPONSE_BYTES {
        return Err(tool_error(
            RESPONSE_TOO_LARGE,
            format!("réponse de {bytes} octets, au plus {MAX_RESPONSE_BYTES}"),
        ));
    }
    Ok(CallToolResult::structured(value))
}
