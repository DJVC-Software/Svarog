//! Les deux outils de la synthèse vocale : `speech_synthesize`,
//! `speech_voices` (SV-148).
//!
//! Le moteur est celui que le binaire câble
//! ([`SpeechEngine`](crate::SpeechEngine)) : construit au premier outil de
//! parole, jamais au démarrage. Les deux outils sont donc publiés quelle que
//! soit la configuration ; un moteur que ce binaire ne livre pas, le mode
//! hors ligne ou une clé absente y deviennent des refus nommés au moment de
//! l'appel — `no_synthesizer`, `offline`, `missing_credential` —, dont les
//! détails nomment la variable d'environnement en cause, jamais une valeur.
//!
//! **Hors de l'exécuteur.** Le port est synchrone, et une synthèse attend
//! un service distant des secondes durant : tenue sur un fil de
//! l'exécuteur, elle ferait attendre tous les outils servis par ce fil.
//! Construire le moteur, lister ses voix, synthétiser et ranger le fichier
//! se jouent donc sur la réserve bloquante de tokio (`engine.rs`, par
//! `tools/blocking.rs`, que l'aperçu emprunte aussi). Le verrou du projet
//! n'est jamais tenu pendant ce temps : il est pris avant, pour savoir où
//! ranger, et après, pour importer.
//!
//! **La voix vit avec le projet** (`shelf.rs`) : rangée dans `voix/` à côté
//! du fichier de projet, sous un nom que la requête seule donne, puis
//! importée par le service, comme `media_import` le fait. Une phrase déjà
//! rangée sous son nom est reprise sans appeler le moteur — ni sa
//! fabrique : hors ligne et sans clé, elle se reprend encore. Le même
//! fichier réimporté garde son identifiant, parce que l'index identifie par
//! le contenu (`media/index.rs`) : aucun second média n'apparaît.
//!
//! **Trois jugements contre les racines.** `voix/` est jugé avant tout,
//! sur l'exécuteur ; rejugé sur le fil de la parole juste avant chaque
//! écriture (`engine.rs`), parce que l'attente du tour et la synthèse
//! laissent des secondes à qui voudrait le remplacer par un lien ; et le
//! fichier lui-même est jugé au chemin exact avant l'import, comme
//! `media_import` juge le sien avant que ffprobe ne l'ouvre — une phrase
//! reprise est un fichier qu'aucune garde n'a vu, et qui peut être un lien.
//! Hors racines, l'appel est refusé ; il ne répond jamais un succès sans
//! `path`.
//!
//! **Le piège de la fermeture.** Le dossier est choisi au début de l'appel,
//! l'import fait à la fin, et le serveur est partagé par toutes ses
//! sessions (SV-275) : une autre peut fermer le projet entre les deux, et
//! en ouvrir un autre. Fermé, l'import est refusé par `no_project` ; un
//! autre projet ouvert, par `project_changed` — le chemin du projet est
//! relu sous le verrou de l'import et comparé à celui que le dossier a
//! suivi, si bien que rien ne s'ouvre entre la comparaison et l'import.
//! Dans les deux cas le fichier reste rangé à côté du premier projet, payé,
//! et le prochain appel sur ce projet le reprend sans frais.
//!
//! **Ce que ces outils ne publient pas.** `language`, que le ticket donne à
//! `synthesize` : la requête du port n'en porte pas, la voix choisie dit sa
//! langue, et un paramètre sans effet est un paramètre dont l'agent croit
//! qu'il en a un. Aucune pagination sur `speech_voices` : le catalogue est
//! celui du moteur, relu à chaque appel, et un curseur sur une liste qu'un
//! service tiers ordonne à sa guise ne saurait pas dire qu'il est périmé.
//! La langue est le filtre ; une liste au-delà de 64 Kio est refusée par
//! `response_too_large`, jamais tronquée.

use std::future::Future;
use std::path::{Path, PathBuf};
use std::pin::Pin;

use rmcp::handler::server::router::tool::ToolRoute;
use rmcp::handler::server::wrapper::Parameters;
use rmcp::model::CallToolResult;
use serde_json::Value;
use svarog_speech::SynthRequest;

use crate::error::adapter::{PATH_OUTSIDE_ROOTS, PROJECT_CHANGED};
use crate::error::{ToolError, ToolFailure, tool_error};
use crate::schema::{SchemaError, described_tool};
use crate::server::SvarogServer;
use crate::tools::blocking::off_the_executor;

use self::engine::{Said, listed, said};
use self::params::{SynthesizeParams, VoicesParams};
use self::shelf::Shelf;

mod engine;
mod params;
mod report;
mod shelf;

pub(super) use shelf::DIR as VOICES_DIR;
#[cfg(test)]
mod tests;

const SYNTHESIZE: &str = "speech_synthesize";
const VOICES: &str = "speech_voices";

// Des faits, pas des conseils : ce qu'il faut pour réussir du premier
// coup, et ce que l'appel coûte au propriétaire du moteur.
const SYNTHESIZE_DESCRIPTION: &str = "Fait dire un texte par une voix du moteur de synthèse du \
    serveur, range le fichier rendu dans le dossier voix à côté du fichier de projet, et \
    l'importe dans le projet ouvert comme un média. Rend media_id, duration, cost (ce que le \
    moteur a facturé, ou null), reused, et path, relatif à sa racine. Chaque synthèse coûte des \
    caractères au compte du propriétaire du moteur. Une phrase déjà rendue — même texte, même \
    voice_id, même speed, même moteur — est reprise du dossier voix sans appeler le moteur, \
    hors ligne compris : reused vaut true et cost null. Le voice_id est l'id d'une voix de \
    speech_voices. Le média se pose sur la timeline par timeline_edit, op insert, sur une piste \
    de kind audio, ses bornes sur la trame du projet : une duration entre deux trames y est \
    refusée par off_frame, et se pose ramenée à la trame précédente que le refus nomme. Refusé \
    si aucun projet n'est ouvert, et par project_changed si une autre session en a ouvert un \
    autre pendant la synthèse : la voix reste rangée à côté du premier. Un moteur indisponible \
    est refusé par no_synthesizer ou offline, qui nomment la variable d'environnement en cause ; une clé \
    absente par missing_credential, qui nomme la variable où elle manque.";
const VOICES_DESCRIPTION: &str = "Liste les voix du moteur de synthèse du serveur dont la langue \
    est language ou la raffine : sr rend aussi sr-Latn-RS, sr-Cyrl ne rend pas sr-Latn. L'id \
    d'une voix est le voice_id de speech_synthesize. Ne synthétise rien ; un moteur distant est \
    joint à chaque appel. Liste entière, sans pagination ; au-delà de 64 Kio, refusée par \
    response_too_large. Refusé comme speech_synthesize quand le moteur est indisponible.";

/// Les deux routes du domaine `speech`.
///
/// # Errors
///
/// [`SchemaError`] si le schéma des paramètres d'un outil ne se génère pas.
pub(crate) fn routes() -> Result<Vec<ToolRoute<SvarogServer>>, SchemaError> {
    Ok(vec![
        ToolRoute::new(
            described_tool::<SynthesizeParams>(SYNTHESIZE, SYNTHESIZE_DESCRIPTION)?,
            SvarogServer::speech_synthesize,
        ),
        ToolRoute::new(
            described_tool::<VoicesParams>(VOICES, VOICES_DESCRIPTION)?,
            SvarogServer::speech_voices,
        ),
    ])
}

/// Ce que rend un outil asynchrone de ce module.
///
/// Un futur boxé et non un `async fn` : l'adaptateur asynchrone de `rmcp`
/// exige un `Pin<Box<dyn Future>>`, pas un `impl Future` opaque.
type Answer<'a> = Pin<Box<dyn Future<Output = Result<CallToolResult, ToolFailure>> + Send + 'a>>;

impl SvarogServer {
    /// `speech_synthesize` : la phrase dite, rangée avec le projet, et
    /// importée.
    fn speech_synthesize(&self, Parameters(params): Parameters<SynthesizeParams>) -> Answer<'_> {
        Box::pin(async move {
            // Ce que la requête refuse d'elle-même — texte vide, trop long,
            // vitesse mal écrite — avant le projet : aucun projet ne la
            // rendrait juste.
            let request = params.request()?;
            let (project, place) = self.shelf(&request)?;
            let engine = self.speech();
            let roots = self.roots().clone();
            let said = off_the_executor(move || said(&engine, &place, &roots, request)).await?;
            Ok(CallToolResult::structured(self.imported(&project, &said)?))
        })
    }

    /// `speech_voices` : le catalogue du moteur, pour une langue.
    fn speech_voices(&self, Parameters(params): Parameters<VoicesParams>) -> Answer<'_> {
        Box::pin(async move {
            let language = params.language()?;
            let engine = self.speech();
            let provider = engine.provider().clone();
            let voices = off_the_executor(move || listed(&engine, &language)).await?;
            Ok(CallToolResult::structured(report::voices(
                &provider, &voices,
            )?))
        })
    }

    /// Où ranger la voix de `request` : à côté du projet ouvert, sous une
    /// racine.
    ///
    /// Le dossier du projet est sous une racine dès que le projet l'est ;
    /// ce que la garde arrête ici, c'est un `voix/` qui serait un lien vers
    /// le dehors. Le refus tombe avant toute lecture ou écriture dans le
    /// dossier, et le chemin n'en sort pas (docs/INGENIERIE.md § 7).
    ///
    /// Rend aussi le chemin du projet, que l'import comparera à celui du
    /// projet ouvert à ce moment-là.
    fn shelf(&self, request: &SynthRequest) -> Result<(PathBuf, Shelf), ToolFailure> {
        let project = self
            .project()?
            .path()
            .map_err(ToolError::from)?
            .to_path_buf();
        let place = Shelf::beside(&project, self.speech().provider(), request);
        if !self.roots().admits(place.dir()) {
            return Err(outside(place.dir()).into());
        }
        Ok((project, place))
    }

    /// La voix rangée, importée dans le projet ouvert par le service, et
    /// ce que la réponse en dit.
    ///
    /// Sur le fil de l'exécuteur, comme `media_import` : ffprobe y sonde un
    /// fichier d'une phrase, et le verrou du projet est tenu le temps de
    /// l'import, pas de la synthèse.
    ///
    /// Le fichier est jugé avant le service, au chemin exact : `relative`
    /// le résout comme `admits`, et rend du même coup la forme publiée.
    ///
    /// Le projet ouvert doit être `project`, celui à côté duquel la voix a
    /// été rangée : relu sous le verrou de l'import, si bien que rien ne
    /// s'ouvre entre la comparaison et l'import (SV-275).
    fn imported(&self, project: &Path, said: &Said) -> Result<Value, ToolFailure> {
        let Some(path) = self.roots().relative(&said.path) else {
            return Err(outside(&said.path).into());
        };
        let mut service = self.project()?;
        if service.path().map_err(ToolError::from)? != project {
            return Err(changed().into());
        }
        let report = service.import_media(&said.path).map_err(ToolError::from)?;
        Ok(report::synthesized(&report, said, &path))
    }
}

/// Le refus d'une voix hors des racines, sans le chemin : un chemin refusé
/// est par définition un chemin absolu hors racines, que l'ADR 0007
/// interdit dans un refus. Il va au journal, en `debug`, sur stderr.
fn outside(path: &Path) -> ToolError {
    tracing::debug!(path = %path.display(), "voix hors des racines");
    tool_error(PATH_OUTSIDE_ROOTS, "voix : hors des racines autorisées")
}

/// Le refus d'une voix dont le projet a été fermé, et un autre ouvert,
/// pendant la synthèse. Sans chemin : celui du premier projet n'a pas à
/// sortir vers une session qui ne l'a peut-être jamais ouvert.
fn changed() -> ToolError {
    tool_error(
        PROJECT_CHANGED,
        "un autre projet a été ouvert pendant la synthèse : la voix reste rangée à côté du premier",
    )
}
