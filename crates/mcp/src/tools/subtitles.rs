//! Les deux outils du domaine `subtitles` : `subtitles_set`, qui attache
//! un `.srt` au projet ouvert sous une langue, et `subtitles_get`, qui le
//! rend.
//!
//! Le premier domaine neuf depuis l'ADR 0007 (§ « Nommage »), et
//! [`ProjectService`](svarog_project::ProjectService) fait déjà le travail
//! : il juge le texte par le lecteur `SubRip` du domaine de la parole,
//! l'écrit dans le répertoire frère du projet et range la piste sous son
//! étiquette. Ces outils valident ce que le schéma ne sait pas dire,
//! appellent le service, et rendent ce qu'il a dit.
//!
//! **L'aller-retour est byte pour byte.** `subtitles_get` rend les octets
//! que `subtitles_set` a reçus, sans normalisation : un fichier corrigé à
//! la main garde sa marque d'ordre d'octets, ses fins de ligne Windows et
//! ses numéros. C'est le critère du ticket, et c'est la seule lecture
//! possible de « identique » — le domaine sait relire un SRT, il ne sait
//! pas le réécrire tel quel.
//!
//! **Le chemin de `set` est borné** (SV-164), et la garde est sa
//! **première** instruction : un `path` hors racines est refusé par
//! `path_outside_roots` avant toute lecture, sans quoi le refus
//! dépendrait de l'existence du fichier visé et deviendrait une sonde du
//! disque. L'ordre porte la règle autant que le refus, et un test le
//! mesure sur un chemin hors racines **et** inexistant. La **lecture**,
//! elle, vient après `project()` : un `path` sous racine mais absent doit
//! rendre `no_project` quand aucun projet n'est ouvert, et non `unreadable`
//! — c'est la décision qu'a déjà prise `render_start`, qui ne sonde pas
//! ffmpeg avant d'avoir un projet.
//!
//! **Ce que `set` accepte, `get` sait le rendre.** Le plafond de l'ADR
//! compte les **octets** d'une réponse ; `maxLength` compte des
//! **caractères**, et rien ne l'applique (`params.rs`). `subtitles_set`
//! forme donc la réponse que `subtitles_get` rendrait, la mesure, et refuse
//! au-delà par `subtitles_too_large` plutôt que d'attacher durablement une
//! piste que l'outil ne saurait plus relire. Sans cela, un `SubRip` serbe
//! cyrillique d'une vingtaine de minutes — 45 000 caractères, 68 000
//! octets — entrait sans un mot et ne ressortait jamais : le critère
//! d'acceptation du ticket cessait de tenir sur un état que l'outil
//! lui-même venait de créer, et précisément sur la langue de sortie du cas
//! fondateur.
//!
//! **Aucun chemin ne sort d'une réponse**, comme des outils des médias et
//! du rendu : le `.srt` attaché vit à un chemin dérivé de celui du projet
//! (`svarog_project`, `io/sibling.rs`), que l'agent n'a pas à connaître —
//! il nomme une langue, et le serveur sait où poser le fichier. **Y compris
//! d'un refus** : une piste à l'index dont le fichier a disparu rend
//! `unreadable_subtitles`, qui nomme la langue, là où le message du domaine
//! aurait imprimé le chemin du projet et celui de son répertoire frère.
//!
//! **L'écriture du `.srt` est immédiate**, et hors du modèle
//! sauvegarde/abandon du projet. `project_new`, `subtitles_set`,
//! `project_close` sans sauvegarde laisse le texte à côté d'un fichier de
//! projet qui n'existe pas ; ré-attacher une langue puis fermer sans
//! sauvegarder rend l'index d'avant et garde le texte neuf. C'est le
//! précédent du `.lock` orphelin de `tools/project.rs`, et `SET_DESCRIPTION`
//! le dit — parce que c'est ce que l'agent constatera.
//!
//! **Ce que ces outils ne font pas.** Ils ne translittèrent pas : le
//! `script?` du ticket n'est pas livré, parce que rendre un SRT dans une
//! autre écriture demande de le relire et de le réécrire, et que
//! `Transcript::from_srt` suivi de `to_srt` n'est pas l'identité — le
//! critère d'acceptation voudrait alors dire deux choses selon que le
//! paramètre est donné ou non. L'écriture se demande dans l'étiquette
//! (`"sr-Cyrl"`), et la translittération appartient à l'étape `Subtitle`
//! de la localisation (SV-128, le journal des tickets).
//! `subtitles_get` ne pagine pas non plus : il refuse au-delà du plafond
//! de l'ADR (« Refus », `report.rs`).

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::Value;

use crate::error::adapter::RESPONSE_TOO_LARGE;
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;

use svarog_project::{LanguageTag, SubtitleTrack};

use crate::tools::tracks::TrackRef;
use crate::tools::words::{Answer, Scope, WordsRequest, texts};

use self::params::{FromTrackParams, GetParams, SetParams, Source, srt_of};
use self::refusal::{fits, too_large, unreadable_subtitles};

pub(crate) use self::refusal::unknown_subtitles;

pub(crate) mod heights;
mod karaoke;
mod params;
mod refusal;
mod report;
#[cfg(test)]
mod tests;

const SET: &str = "subtitles_set";
const GET: &str = "subtitles_get";

/// Ce que l'objet d'une réponse pèse au plus (ADR 0007) : 64 Kio d'UTF-8.
const MAX_RESPONSE_BYTES: usize = 64 * 1024;

// Les descriptions sont en français, comme celles des champs, que la doc
// rustdoc donne : l'agent lit un seul schéma, pas deux langues.
const SET_DESCRIPTION: &str = "Attache des sous-titres au projet ouvert sous une langue : le \
    texte SubRip est donné en clair (srt), lu dans un fichier (path) ou écrit d'après des mots \
    horodatés (words, une réplique par mot), une seule de ces sources. words: {from_track: \
    \"Voix\"} trouve lui-même le temps de chaque mot de la piste, en un appel : la voix est \
    transcrite dans la langue des sous-titres, ou alignée sur text (texts, un par clip) quand \
    le texte est connu ; refusé comme media_analyze op words. Une \
    langue déjà attachée est remplacée, texte et mode. Le texte est écrit à côté du projet au \
    moment de l'appel : une fermeture sans sauvegarde ne le retire pas et ne le remet pas dans \
    son état précédent ; project_save met la piste dans le fichier de projet. Le mode dit ce \
    qu'un rendu en fera : sidecar livre un .srt à côté de la sortie, burn_in incruste le texte \
    dans l'image et exige un style. Refusé si aucun projet n'est ouvert, si le texte n'est pas \
    du SubRip, ou s'il est trop lourd pour que subtitles_get puisse le rendre.";
const GET_DESCRIPTION: &str = "Rend les sous-titres attachés au projet ouvert sous une langue, \
    octet pour octet tels qu'ils ont été attachés, avec le mode de la piste. Le fichier est relu \
    du disque à chaque appel. Ne pagine pas : la réponse entière tient sous 64 Kio — de l'ordre \
    de quinze minutes de parole dense en serbe cyrillique, deux fois plus en alphabet latin — et \
    au-delà elle est refusée plutôt que tronquée ; subtitles_set refuse déjà ce qui ne tiendrait \
    pas. Refusé si aucun projet n'est ouvert, si aucune piste n'est attachée à cette langue, ou \
    si le fichier de la piste a disparu du disque depuis l'attache.";

/// Les deux routes du domaine `subtitles`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<SetParams>(SET, SET_DESCRIPTION)?,
            SvarogServer::subtitles_set,
        ),
        ToolRoute::new(
            described_tool::<GetParams>(GET, GET_DESCRIPTION)?,
            SvarogServer::subtitles_get,
        ),
    ])
}

impl SvarogServer {
    /// `subtitles_set` : le texte écrit à côté du projet, la piste rangée
    /// sous sa langue.
    ///
    /// Asynchrone pour `words: { from_track }`, dont la transcription
    /// tourne hors de l'exécuteur, le verrou du projet relâché (SV-451).
    fn subtitles_set(&self, Parameters(params): Parameters<SetParams>) -> Answer<'_> {
        Box::pin(async move {
            // Le chemin d'abord, comme pour les outils du cycle de vie : un
            // `path` hors racines se refuse sans que le fichier visé soit
            // ouvert. La lecture, elle, attend d'avoir un projet.
            let source = params.source(self.roots())?;
            let language = params.language()?;
            let track = params.track()?;
            let source = match source {
                Source::Track(from) => {
                    // Le refus du projet avant la transcription, qui
                    // coûte des secondes, comme avant la lecture.
                    self.project()?.require_open().map_err(ToolError::from)?;
                    Source::Words(self.track_srt(from, &language).await?)
                }
                other => other,
            };
            self.attach(source, &language, &track)
        })
    }

    /// Les sous-titres de la piste `from`, une réplique par mot.
    async fn track_srt(
        &self,
        from: FromTrackParams,
        language: &LanguageTag,
    ) -> Result<String, ToolFailure> {
        let request = WordsRequest {
            scope: Scope::Track(TrackRef::Name(from.from_track)),
            texts: texts(from.text, from.texts)?,
            language: Some(language.clone()),
            model: from.model.unwrap_or_default().into(),
        };
        Ok(srt_of(&self.words(request).await?)?)
    }

    /// Le texte de `source` attaché sous `language`.
    fn attach(
        &self,
        source: Source,
        language: &LanguageTag,
        track: &SubtitleTrack,
    ) -> Result<CallToolResult, ToolFailure> {
        let mut service = self.project()?;
        // Le refus du service avant la lecture : `self.project()` ne rend
        // qu'un verrou, et sans cette ligne un `path` sous racine mais
        // absent rendrait `unreadable` à qui n'a pas de projet ouvert.
        service.require_open().map_err(ToolError::from)?;
        let parameter = source.parameter();
        let srt = source.read()?;
        fits(language, track, &srt, parameter)?;
        service
            .attach_subtitles(language.clone(), track.clone(), &srt)
            .map_err(ToolError::from)?;
        let languages = service.subtitle_languages().map_err(ToolError::from)?;
        Ok(structured(report::attached(language, track, &languages))?)
    }

    /// `subtitles_get` : la piste attachée sous la langue demandée, et son
    /// texte relu du disque.
    fn subtitles_get(
        &self,
        Parameters(params): Parameters<GetParams>,
    ) -> Result<CallToolResult, ToolFailure> {
        let language = params.language()?;
        let service = self.project()?;
        // Le service dit lui-même qu'aucun projet n'est ouvert, et c'est
        // la première chose qu'il dit : une piste absente d'un projet
        // fermé n'est pas une piste absente.
        let track = service.subtitles(&language).map_err(ToolError::from)?;
        let srt = service
            .subtitle_srt(&language)
            .map_err(|refusal| unreadable_subtitles(&language, refusal))?;
        // Les deux tiennent de la même présence à l'index : les apparier
        // laisse un seul refus, et aucune branche que rien n'atteint —
        // c'est déjà la règle de `render/subtitles.rs`, et deux frontières
        // voisines ne s'écrivent pas selon deux règles opposées.
        let (track, srt) = track
            .zip(srt)
            .ok_or_else(|| unknown_subtitles(&language, "language"))?;
        Ok(structured(report::read(&language, track, &srt))?)
    }
}

/// Le résultat d'un outil, son objet de réponse sous le plafond de
/// l'ADR 0007.
///
/// Quatrième écriture de cette fonction dans le crate (`tools/media.rs`,
/// `tools/timeline/render.rs`, `tools/render.rs`) : les réunir est un
/// rangement qui touche trois domaines livrés, hors du périmètre de ce
/// ticket.
///
/// Ici, elle n'est pas décorative. Un SRT n'a pas de borne : celle de
/// `set` est publiée dans le schéma (`params.rs`), celle de `get` est ce
/// refus — le fichier a pu grandir sur le disque depuis l'attache.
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
