//! Les trois outils par le protocole, sur une vraie file de rendu dont le
//! moteur est d'épreuve.
//!
//! Le moteur, ce qu'il reçoit et ce qu'il pousse vivent dans `engine.rs` ;
//! ici, la session, le serveur et les lectures que les tests répètent. La
//! file, elle, est la vraie [`RenderQueue`] : ce qui est mesuré ici est ce
//! que l'outil en tire.
//!
//! **La file travaille sur des fils `std`, et rien ne les synchronise avec
//! le test.** Entre la soumission et la prise, entre la demande d'arrêt et
//! l'issue, il y a un délai. [`until`] l'attend, borné : son dépassement
//! est un échec, pas un test qui se saute. Aucune assertion n'est jamais
//! gardée par un « si ça a déjà commencé ».
//!
//! **Un seul fil de rendu.** L'ordre des prises est alors celui des
//! soumissions, et un rendu qu'on tient occupe la seule place : le suivant
//! reste en attente aussi longtemps qu'on veut. C'est ce qui rend `queued`
//! observable sans course.

use std::error::Error as StdError;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use svarog_render::RenderQueue;

use crate::testing::{self, Ready, Session, Workspace};

use super::{CANCEL, START, STATUS};

use self::engine::{
    Fade, Outcome, Received, Script, ScriptedRenderer, finished, measured, scripted,
};

mod budget;
mod closing;
mod cover;
mod dispatch;
mod engine;
mod framing;
mod lifecycle;
mod mixdown;
mod notifying;
mod paging;
mod refusals;
// Une sortie sous le dossier provisoire du système (SV-491).
mod scratch;
mod subtitles;

/// Un seul rendu à la fois.
const ONE: NonZeroUsize = match NonZeroUsize::new(1) {
    Some(one) => one,
    None => unreachable!(),
};

/// Le pas entre deux interrogations, côté test comme côté moteur.
const BEAT: Duration = Duration::from_millis(5);

/// Au-delà, un état attendu ne viendra plus : c'est un échec.
const DEADLINE: Duration = Duration::from_secs(10);

/// Le temps d'horloge qu'un rendu abouti rapporte, en millièmes.
const ELAPSED_MILLIS: u64 = 1_234;

/// Une session sur un serveur dont la file de rendu tourne sur `renderer`,
/// à un seul fil. Aucun projet n'est ouvert.
fn served(workspace: &Workspace, renderer: ScriptedRenderer) -> Result<Session, Box<dyn StdError>> {
    let queue = Arc::new(RenderQueue::new(Arc::new(renderer), ONE)?);
    let server = testing::server_with(workspace.path(), Arc::new(Ready(queue)))?;
    Ok(Session::serve(server))
}

/// Une session sur le projet déjà écrit en `path`.
///
/// `project_open` et non `project_new` : c'est le seul chemin par lequel
/// une session atteigne deux clips adjacents — donc une coupe, donc un
/// fondu à poser — sans importer de média, donc sans ffmpeg.
async fn bench_opening(
    workspace: &Workspace,
    renderer: ScriptedRenderer,
    path: &Path,
) -> Result<Session, Box<dyn StdError>> {
    let mut session = served(workspace, renderer)?;
    let params = json!({ "path": path.to_string_lossy() });
    let opened = session.call("project_open", params).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok(session)
}

/// Une session sur un projet ouvert, dont la file de rendu tourne sur
/// `renderer`, à un seul fil.
async fn bench(
    workspace: &Workspace,
    renderer: ScriptedRenderer,
) -> Result<Session, Box<dyn StdError>> {
    let mut session = served(workspace, renderer)?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Rendu",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let opened = session.call("project_new", params).await?;
    if opened["isError"] == json!(true) {
        return Err(format!("projet non ouvert : {opened}").into());
    }
    Ok(session)
}

/// La réponse d'un outil qui a abouti.
fn success(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] == json!(true) {
        return Err(format!("refus inattendu : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Le refus qu'un résultat porte : `{ code, message, details }`.
fn refusal(result: &Value) -> Result<&Value, Box<dyn StdError>> {
    if result["isError"] != json!(true) {
        return Err(format!("résultat sans refus : {result}").into());
    }
    result
        .get("structuredContent")
        .ok_or_else(|| format!("contenu structuré absent : {result}").into())
}

/// Lance un rendu vers `output`, sous le répertoire du test, et rend son
/// identifiant.
///
/// La sortie est jointe à `workspace` parce que c'est la seule racine que le
/// serveur d'épreuve déclare (`testing.rs`) : un nom nu résoudrait contre le
/// répertoire courant du processus — celui du crate sous `nextest` —, et
/// serait refusé par `path_outside_roots`.
async fn start(
    session: &mut Session,
    workspace: &Workspace,
    output: &str,
) -> Result<String, Box<dyn StdError>> {
    start_with(session, workspace, output, "youtube_1080p").await
}

/// Lance un rendu vers `output` sous `preset` et rend son identifiant.
async fn start_with(
    session: &mut Session,
    workspace: &Workspace,
    output: &str,
    preset: &str,
) -> Result<String, Box<dyn StdError>> {
    let path = workspace.path().join(output);
    let started = session
        .call(
            START,
            json!({ "output": path.to_string_lossy(), "preset": preset }),
        )
        .await?;
    success(&started)?["render_id"]
        .as_str()
        .map(ToOwned::to_owned)
        .ok_or_else(|| format!("render_id absent : {started}").into())
}

/// L'objet du rendu `id`, tel que `render_status` le rend.
async fn state(session: &mut Session, id: &str) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(STATUS, json!({ "render_id": id })).await?;
    let page = success(&result)?;
    page["renders"]
        .as_array()
        .and_then(|renders| renders.first())
        .cloned()
        .ok_or_else(|| format!("rendu absent de la page : {page}").into())
}

/// Ce que le moteur a reçu au lancement de rang `rank`, une fois qu'il l'a
/// reçu.
///
/// La file marque un rendu `running` quand elle le *prend*, avant
/// d'appeler le moteur : lire le registre sur la seule foi de l'état serait
/// une course.
///
/// # Errors
///
/// Au-delà de [`DEADLINE`], le lancement n'a pas eu lieu : c'est un échec.
async fn launched(script: &Script, rank: usize) -> Result<Received, Box<dyn StdError>> {
    let deadline = Instant::now() + DEADLINE;
    loop {
        if let Ok(received) = script.received(rank) {
            return Ok(received);
        }
        if Instant::now() >= deadline {
            return Err(format!("lancement de rang {rank} jamais reçu").into());
        }
        tokio::time::sleep(BEAT).await;
    }
}

/// L'objet du rendu `id` une fois dans l'état `wanted`.
///
/// # Errors
///
/// Au-delà de [`DEADLINE`], l'état n'est pas venu : c'est un échec, et le
/// dernier état lu le dit.
async fn until(session: &mut Session, id: &str, wanted: &str) -> Result<Value, Box<dyn StdError>> {
    let deadline = Instant::now() + DEADLINE;
    loop {
        let render = state(session, id).await?;
        if render["status"] == json!(wanted) {
            return Ok(render);
        }
        if Instant::now() >= deadline {
            return Err(format!("« {wanted} » jamais atteint : {render}").into());
        }
        tokio::time::sleep(BEAT).await;
    }
}
