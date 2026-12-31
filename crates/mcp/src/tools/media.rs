//! Les trois outils d'entrée des médias : `media_import`, `media_list`,
//! `media_info` ; et `media_analyze`, qui analyse un média sans l'écouter
//! (`analyze.rs`, SV-395).
//!
//! [`MediaService`](svarog_media::MediaService) fait déjà tout le travail
//! (SV-064) — sonder, identifier par le contenu, indexer, produire le
//! proxy et la vignette par le cache —, et
//! [`ProjectService`](svarog_project::ProjectService) lui confie l'index du
//! projet ouvert (SV-119). Ces outils valident ce que le schéma ne sait pas
//! dire, appellent le service, et rendent ce qu'il a dit.
//!
//! **Les trois exigent un projet ouvert.** L'import le demande au service,
//! qui refuse lui-même par `no_project`. Les deux lectures, elles,
//! liraient un index vide sans projet ouvert, et rendraient un média
//! inconnu ou une liste vide : l'agent apprendrait que son média n'existe
//! pas, quand c'est son projet qui n'est pas ouvert. Elles demandent donc
//! le montage d'abord, pour le même refus.
//!
//! **Le `path` de l'import est borné** (SV-164), comme celui des outils du
//! cycle de vie (SV-141) : il passe par `tools/paths::checked` avant le
//! service, et un chemin hors racines est refusé par `path_outside_roots`.
//! La garde tombe avant le service parce qu'`import_media` lance ffprobe
//! sur le chemin : sonder un fichier hors racine est déjà l'accès que
//! docs/INGENIERIE.md § 7 interdit, et c'est ce qu'un test mesure, en
//! visant un fichier qui existe — la sonde rendrait sinon `not_found`.
//!
//! **Les deux lectures ne prennent aucun chemin, et ce qu'elles touchent
//! est borné ailleurs** : `media_info` relance ffmpeg sur le chemin d'une
//! entrée de l'index quand le cache a évincé sa vignette, et ce chemin
//! vient du fichier de projet. Il tombe sous une racine parce que
//! l'ouverture l'exige (`svarog_project::PathGuard`, SV-164) — un projet
//! qui nomme un média hors racines ne s'ouvre pas —, et c'est ce qui rend
//! ses quatre refus (`not_found`, `media_unreadable`, `unsupported`,
//! `timeout`) conformes à l'ADR 0007, qui n'interdit qu'un chemin absolu
//! **hors** racines.
//!
//! Le cache, lui, est **hors** des racines par construction : l'y
//! soumettre casserait le serveur dès que `SVAROG_CACHE_DIR` pointe
//! ailleurs. Deux tests l'observent — `roots::tests`, sans condition, et
//! `tests/importing.rs` de bout en bout quand les fixtures sont là.
//!
//! **Aucun chemin ne ressort d'une réponse** — seul le nom d'un fichier en
//! sort (`report.rs`).
//!
//! **Ce que ces outils lancent.** `media_import` lance ffprobe, puis
//! ffmpeg pour le proxy que la politique demande et pour la vignette :
//! c'est le premier outil du serveur qui lance un processus, et le premier
//! à dire que ffmpeg manque. `media_info` peut en lancer un aussi, quand
//! le cache a évincé la vignette qu'il redemande. `media_list` ne lance
//! rien : il lit l'index.

use std::future::Future;
use std::pin::Pin;

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::{Value, json};
use svarog_project::ProjectService;

use crate::error::adapter::{INVALID_CURSOR, RESPONSE_TOO_LARGE};
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;
use crate::tools::paths::{self, ToolPath};

use self::analyze::AnalyzeParams;
use self::params::{ImportParams, InfoParams, ListParams};

// Le type MIME d'une image, qu'annoncent aussi les blocs de `preview`.
pub(in crate::tools) use self::beats::column;
pub(in crate::tools) use self::thumbnail::mime;

mod analyze;
mod beats;
mod generate;
mod import;
mod params;
mod placed;
mod report;
mod sfx;
mod shelve;
mod silences;
mod stream;
#[cfg(test)]
mod tests;
mod thumbnail;
mod transition;
mod words;

const IMPORT: &str = "media_import";
const LIST: &str = "media_list";
const INFO: &str = "media_info";
const ANALYZE: &str = "media_analyze";

/// Ce que rend `media_import`, qui peut attendre un fournisseur (SV-472).
type Answer<'a> = Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

/// Ce que l'objet d'une réponse pèse au plus (ADR 0007, « Taille de
/// réponse ») : 64 Kio d'UTF-8. Les blocs image ne comptent pas, ils ont
/// leur propre plafond (`thumbnail.rs`).
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

// Les descriptions sont en français, comme celles des champs, que la doc
// rustdoc donne : l'agent lit un seul schéma, pas deux langues.
const IMPORT_DESCRIPTION: &str = "Importe un fichier dans le projet ouvert : le sonde, \
    l'identifie par son contenu, l'inscrit à l'index, et produit son proxy de travail et sa \
    vignette. Une suite d'images (rendu Blender) s'importe comme une vidéo, sans encodage \
    préalable : path = son motif …/frames/%05d.png ou son dossier, frame_rate sa cadence \
    (celle de la timeline par défaut) ; une image manquante est refusée (sequence_gap). Le même contenu importé deux fois garde son identifiant et n'est pas réencodé. \
    Rend media_id et info — durée exacte et lisible, flux, dimensions, cadence — : media_info \
    est inutile juste après. Pour poser le fichier, timeline_edit prend aussi source.path, sans \
    import préalable. Avec track (nom exact d'une piste), le média est aussi posé à at (0 par \
    défaut) par un lot de timeline_edit, un pas d'historique, et la réponse porte aussi ce que ce \
    lot rend (created_clip_ids…) ; cuts, une liste d'instants de la source ou le chemin d'un \
    cuts.json, le coupe en ses plans, un clip par plan, bout à bout, où poser ensuite des \
    transitions ; snap frame arrondit la pose et les coupes à la trame. Une pose refusée l'est \
    par batch_failed (index 0 la pose, 1 les coupes), le média restant importé. Lance ffprobe \
    puis ffmpeg. Refusé si aucun projet n'est ouvert. Au lieu de path, generate {kind voice|effect|music, \
    prompt, provider, reference?, duration?, voice?} fait générer le son par un fournisseur branché et \
    confirmé dans la fenêtre (provider_unplugged, provider_unconfirmed sinon ; example_unsupported, \
    generation_failed), le range dans generer/ à côté du projet, puis l'importe ; la réponse porte \
    aussi generated {provider, kind, file_name, cost}. Au lieu de path, sfx_library {dir, name} \
    range chaque son du dossier dans la bibliothèque de bruitages comme une variante de name \
    (silences de bord coupés à -60 dB sous la crête, crête ramenée à -1 dBFS, numérotée à la suite \
    sans rien écraser, le dossier seulement lu), sans projet ouvert ni import ; rend shelved \
    [{variant, file_name, source_file, duration, source_peak_db}] et declined [{source_file, \
    reason}], un fichier refusé n'arrêtant pas le lot ; add_sfx {name, variant} les pose ensuite.";
const LIST_DESCRIPTION: &str = "Liste les médias du projet ouvert, par identifiant croissant, \
    une page à la fois. Ne lance aucun processus. Refusé si aucun projet n'est ouvert. Avec \
    library: \"sfx\", liste plutôt les bruitages que timeline_edit add_sfx pose par leur nom, \
    chacun avec ses variantes, sans projet ouvert.";
const INFO_DESCRIPTION: &str = "Décrit un média du projet ouvert — conteneur, durée, flux — et \
    joint sa vignette en bloc image, au plus 32 Kio ; un média sans image n'en a pas. La \
    vignette est refaite si le cache l'a évincée. Refusé si aucun projet n'est ouvert.";

/// Les quatre routes du domaine `media`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<ImportParams>(IMPORT, IMPORT_DESCRIPTION)?,
            SvarogServer::media_import,
        ),
        ToolRoute::new(
            described_tool::<ListParams>(LIST, LIST_DESCRIPTION)?,
            SvarogServer::media_list,
        ),
        ToolRoute::new(
            described_tool::<InfoParams>(INFO, INFO_DESCRIPTION)?,
            SvarogServer::media_info,
        ),
        ToolRoute::new(
            described_tool::<AnalyzeParams>(ANALYZE, analyze::DESCRIPTION)?,
            SvarogServer::media_analyze,
        ),
    ])
}

/// Tout le catalogue du projet que `service` tient, une ligne de
/// `media_list` par média, dans l'ordre de l'index et sans page : ce que
/// la ressource du projet porte (SV-156), dans la forme que la fenêtre de
/// montage lit déjà.
pub(crate) fn catalog(service: &ProjectService) -> Vec<Value> {
    service
        .media()
        .list()
        .map(|(id, entry)| report::listed(id, entry))
        .collect()
}

/// Le résultat d'un outil, son objet de réponse sous le plafond de
/// l'ADR 0007.
///
/// Les outils d'ici bornent ce qu'ils rendent — une page de deux cents
/// lignes au plus, la description d'un seul média —, mais un conteneur aux
/// flux innombrables ferait déborder la seconde. Un dépassement est un
/// refus, jamais une troncature : une réponse tronquée est une réponse
/// fausse que l'agent lit comme complète.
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

impl SvarogServer {
    /// `media_import` : le fichier sondé, identifié, indexé, avec son
    /// proxy et sa vignette ; ou le son généré d'abord (SV-472).
    fn media_import(&self, Parameters(mut params): Parameters<ImportParams>) -> Answer<'_> {
        Box::pin(async move {
            if params.sfx_library.is_some() {
                return Ok(structured(self.sfx_shelved(&mut params).await?)?);
            }
            let made = match (params.generate.take(), &params.path) {
                (Some(_), Some(_)) => {
                    return Err(import::exclusive("path et generate : l'un ou l'autre"));
                }
                (None, None) => {
                    return Err(import::exclusive(
                        "path, generate ou sfx_library : l'un des trois",
                    ));
                }
                (Some(asked), None) => Some(self.generated(asked).await?),
                (None, Some(_)) => None,
            };
            let path = match (&made, &params.path) {
                (Some(made), _) => {
                    paths::checked(&ToolPath::from(made.file.as_path()), self.roots(), "path")?
                }
                (None, Some(path)) => paths::checked(path, self.roots(), "path")?,
                (None, None) => {
                    return Err(import::exclusive(
                        "path, generate ou sfx_library : l'un des trois",
                    ));
                }
            };
            let expected = made.as_ref().map(|made| made.project.as_path());
            let mut answer = self.import_checked(&mut params, &path, expected)?;
            if let Some(made) = made {
                answer["generated"] = made.report;
            }
            Ok(structured(answer)?)
        })
    }

    /// `media_list` : une page du catalogue, et de quoi lire la suivante.
    fn media_list(
        &self,
        Parameters(params): Parameters<ListParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        if params.library.is_some() {
            return Ok(structured(self.sfx_listing()?)?);
        }
        let page = params.page()?;
        let service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let media = service.media();
        // Un curseur dont le média n'est plus là est périmé : l'état a
        // changé depuis, et reprendre après un média retiré sauterait la
        // ligne suivante sans que rien ne le dise (ADR 0007).
        if let Some(last) = page.after
            && media.info(last).is_err()
        {
            return Err(stale_cursor().into());
        }
        Ok(structured(report::listing(media.list(), &page))?)
    }

    /// `media_info` : ce que la sonde a dit d'un média, et son image.
    fn media_info(
        &self,
        Parameters(params): Parameters<InfoParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        let id = params.id()?;
        let mut service = self.project()?;
        service.editor().map_err(ToolError::from)?;
        let found = service.media_thumbnail(id).map_err(ToolError::from)?;
        let thumbnail = thumbnail::read(id, found)?;
        let entry = service.media().info(id).map_err(ToolError::from)?;
        let described = json!({
            "file_name": report::file_name(entry),
            "info": report::described(&entry.info),
            "has_proxy": entry.proxy.is_some(),
            "thumbnail": thumbnail.state(),
        });
        let mut result = structured(described)?;
        result.content.extend(thumbnail.block());
        Ok(result)
    }
}

/// Le refus d'un curseur qui ne désigne plus rien.
fn stale_cursor() -> ToolError {
    tool_error(
        INVALID_CURSOR,
        "cursor : le média où reprendre n'est plus dans l'index",
    )
    .with_details(json!({ "parameter": "cursor" }))
}
