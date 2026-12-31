//! Ce que devient un appel dont l'outil panique (SV-219), sur une vraie
//! session : une erreur `-32603` à son identifiant, une ligne au journal,
//! et le verrou du projet toujours refusé s'il a été empoisonné.
//!
//! **Ce que ces épreuves ne prouvent pas : que le serveur survit.** Il
//! survivait déjà sans garde. Mesuré sur cette session d'épreuve, garde
//! retirée de `call_tool` : l'appel qui panique ne reçoit rien en 3 s,
//! puis `tools/list` rend ses 17 outils — les 14 publiés avant SV-147 et
//! ces 3 — et `project_new` aboutit ; après
//! une panique sous le verrou du projet, `project_save` rend déjà `-32603`
//! « le verrou du projet est empoisonné ». Une épreuve qui ne vérifierait
//! que « l'appel suivant répond » passerait donc sans garde. Ce qui tombe,
//! c'est la **réponse** à l'appel qui panique : elle ne vient jamais, et
//! [`within`] le constate au bout de son délai.
//!
//! Chaque épreuve dit les mutations qui la font tomber ; toutes ont été
//! rejouées, et les commandes sont consignées sous SV-219 dans
//! le journal des tickets.
//!
//! Les outils qui paniquent sont montés sur le serveur de production, à
//! côté de ses outils, pour ces seules épreuves : le catalogue sous
//! instantané ne les voit pas.

use std::time::Duration;

use rmcp::handler::server::router::tool::ToolRoute;

use super::*;
use crate::error::ToolFailure;
use crate::testing::Journal;

mod resource;

/// Synchrone : panique au premier `poll` du routeur, charge formatée — une
/// `String`.
const NOW: &str = "probe_panic_now";

/// Asynchrone : rend la main une fois, puis panique au `poll` suivant,
/// charge littérale — un `&'static str`.
const LATER: &str = "probe_panic_later";

/// Panique en tenant le verrou du projet.
const LOCKED: &str = "probe_panic_locked";

/// Ce qu'une réponse peut tarder. Sans garde, elle ne vient jamais : c'est
/// ce délai qui fait tomber l'épreuve, au lieu de la suspendre.
const PATIENCE: Duration = Duration::from_secs(5);

/// Ce que l'agent écrit dans l'appel, et qu'aucune trace ne recopie.
const MARKER: &str = "texte-de-l-agent-7f3a";

/// Le nombre que la charge recopie, et un texte de l'agent.
#[derive(Debug, Deserialize, schemars::JsonSchema)]
#[serde(deny_unknown_fields)]
struct PanicParams {
    /// Le nombre que la charge de la panique recopie.
    #[serde(default)]
    n: u32,
    /// Un texte libre de l'agent.
    #[serde(default)]
    #[expect(
        dead_code,
        reason = "aucun outil ne le lit : seule une garde qui journaliserait l'appel le recopierait"
    )]
    note: String,
}

#[expect(clippy::panic, reason = "l'outil d'épreuve n'existe que pour paniquer")]
fn panic_now(Parameters(params): Parameters<PanicParams>) -> Result<String, ToolError> {
    panic!("charge {}", params.n)
}

#[expect(clippy::panic, reason = "l'outil d'épreuve n'existe que pour paniquer")]
async fn panic_later(Parameters(_): Parameters<PanicParams>) -> Result<String, ToolError> {
    tokio::task::yield_now().await;
    panic!("charge rendue après un await")
}

#[expect(clippy::panic, reason = "l'outil d'épreuve n'existe que pour paniquer")]
fn panic_locked(
    server: &SvarogServer,
    Parameters(_): Parameters<PanicParams>,
) -> Result<String, ToolFailure> {
    // Nommée et non `_` : la garde du verrou doit être tenue quand la
    // panique part, sans quoi le verrou ne s'empoisonne pas.
    let _service = server.project()?;
    panic!("charge sous le verrou du projet")
}

/// Le serveur de production, les trois outils qui paniquent montés à côté
/// des siens.
fn panicking_server(workspace: &Workspace) -> Result<SvarogServer, Box<dyn StdError>> {
    let schema = schema_for_input::<PanicParams>()?;
    let tool = |name: &'static str| Tool::new(name, "Outil d'épreuve qui panique.", schema.clone());
    let mut server = testing::server(workspace.path())?;
    for route in [
        ToolRoute::new(tool(NOW), panic_now),
        ToolRoute::new(tool(LATER), panic_later),
        ToolRoute::new(tool(LOCKED), panic_locked),
    ] {
        server.tool_router.add_route(route);
    }
    Ok(server)
}

/// La réponse à `method`, ou une erreur si elle n'est pas venue à temps.
///
/// `Session::ask` n'a aucun délai : sans celui-ci, une garde retirée
/// suspendrait la suite au lieu de la faire tomber.
async fn within(
    session: &mut Session,
    method: &str,
    params: Value,
) -> Result<Value, Box<dyn StdError>> {
    tokio::time::timeout(PATIENCE, session.ask(method, params))
        .await
        .map_err(|_| format!("aucune réponse à {method} en {PATIENCE:?}"))?
}

/// La réponse à un appel de `tool`, qui doit être l'erreur JSON-RPC
/// interne et rien d'autre.
async fn internal_error(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let params = json!({ "name": tool, "arguments": arguments });
    let reply = within(session, "tools/call", params).await?;
    assert!(reply.get("result").is_none(), "{reply}");
    // Le littéral et non `ErrorCode::INTERNAL_ERROR` : la constante que la
    // garde lit ne garderait rien.
    assert_eq!(reply["error"]["code"], json!(-32603), "{reply}");
    Ok(reply)
}

/// La seule ligne `ERROR` du journal.
fn the_only_error(journal: &Journal) -> Result<String, Box<dyn StdError>> {
    let lines = journal.lines();
    let errors: Vec<&String> = lines.iter().filter(|line| line.contains("ERROR")).collect();
    match errors[..] {
        [line] => Ok(line.clone()),
        _ => Err(format!("une seule ligne ERROR attendue : {lines:#?}").into()),
    }
}

/// Un outil synchrone qui panique : l'appel reçoit `-32603` à son
/// identifiant.
///
/// Tombe, mutations rejouées : garde retirée, garde posée sur la seule
/// construction du futur du routeur, panique relancée après le journal —
/// aucune réponse en 5 s ; panique rendue en résultat `isError` — un
/// `result` là où `-32603` est attendu. La suite, `tools/list` puis
/// `project_new`, répondait déjà sans garde : elle n'est pas la preuve,
/// elle ne tient qu'une garde qui fermerait la session.
#[tokio::test]
async fn a_tool_that_panics_answers_an_internal_error() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(panicking_server(&workspace)?);
    internal_error(&mut session, NOW, json!({ "n": 1 })).await?;
    let listed = within(&mut session, "tools/list", json!({})).await?;
    assert!(listed["result"]["tools"].is_array(), "{listed}");
    let arguments = json!({
        "path": workspace.path().join("apres.svarog").to_string_lossy(),
        "name": "Après",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let params = json!({ "name": "project_new", "arguments": arguments });
    let created = within(&mut session, "tools/call", params).await?;
    assert_eq!(
        created["result"]["structuredContent"],
        json!({}),
        "{created}"
    );
    session.end().await?;
    Ok(())
}

/// Un outil qui rend la main avant de paniquer : la panique part d'un
/// `poll` ultérieur, et l'appel reçoit `-32603` quand même.
///
/// Tombe, mutation rejouée : garde du seul premier `poll` — l'épreuve
/// synchrone passe alors, celle-ci ne reçoit rien en 5 s.
#[tokio::test]
async fn a_tool_that_panics_after_yielding_answers_an_internal_error() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(panicking_server(&workspace)?);
    internal_error(&mut session, LATER, json!({})).await?;
    session.end().await?;
    Ok(())
}

/// Une panique sous le verrou du projet : l'appel reçoit `-32603`, et
/// l'appel suivant trouve le verrou empoisonné et le refuse — la garde ne
/// le reprend pas.
///
/// Tombe, mutations rejouées : garde retirée — le premier appel ne reçoit
/// rien ; `project()` qui reprend le verrou par `into_inner`, ou garde qui
/// appelle `clear_poison` — le second appel rend `no_project` en
/// résultat. Le second `-32603`, seul, venait déjà sans garde.
#[tokio::test]
async fn a_panic_under_the_project_lock_leaves_it_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(panicking_server(&workspace)?);
    internal_error(&mut session, LOCKED, json!({})).await?;
    let reply = internal_error(&mut session, "project_save", json!({})).await?;
    let message = reply["error"]["message"].as_str().ok_or("message absent")?;
    assert!(message.contains("empoisonné"), "{reply}");
    session.end().await?;
    Ok(())
}

/// Sur le serveur partagé du transport HTTP (SV-275), chaque session tient
/// un clone du même serveur : une panique sous le verrou du projet, dans
/// l'une, le laisse empoisonné pour l'autre, et pour une session neuve —
/// la reconnexion d'un client. En stdio, se reconnecter relance le
/// processus ; en HTTP, seul le redémarrage du serveur rend le projet.
///
/// Tombe si un clone portait son propre verrou, ou si une session neuve
/// reprenait le verrou empoisonné : la seconde ou la troisième recevrait
/// un résultat là où `-32603` est attendu.
#[tokio::test]
async fn a_panic_under_the_project_lock_poisons_it_for_every_session_new_ones_too() -> TestResult {
    let workspace = Workspace::new()?;
    let server = panicking_server(&workspace)?;
    let mut panicking = Session::serve(server.clone());
    let mut other = Session::serve(server.clone());
    internal_error(&mut panicking, LOCKED, json!({})).await?;
    let mut reconnected = Session::serve(server);
    for session in [&mut other, &mut reconnected] {
        let reply = internal_error(session, "timeline_inspect", json!({})).await?;
        let message = reply["error"]["message"].as_str().ok_or("message absent")?;
        assert!(message.contains("empoisonné"), "{reply}");
    }
    panicking.end().await?;
    other.end().await?;
    reconnected.end().await?;
    Ok(())
}

/// Une panique laisse une ligne `error`, une seule, qui nomme l'outil et
/// dit la charge ; ni elle ni la réponse ne recopient l'argument de
/// l'agent, et la réponse ne porte pas la charge.
///
/// Tombe, mutations rejouées : journal retiré (aucune ligne), en double
/// (deux), arguments recopiés avec l'outil (le marqueur au journal),
/// charge lue en `&str` seulement ou boîte passée à la place de la charge
/// (`<charge sans texte>`), et l'épreuve jouée sur un exécuteur
/// `multi_thread` (aucune ligne : l'abonné du fil ne voit pas les fils
/// ouvriers).
#[tokio::test]
async fn a_panic_is_journaled_once_with_its_tool_and_payload() -> TestResult {
    let (journal, _subscribed) = Journal::on_this_thread("svarog_mcp=trace,rmcp=off");
    let workspace = Workspace::new()?;
    let mut session = Session::serve(panicking_server(&workspace)?);
    let reply = internal_error(&mut session, NOW, json!({ "n": 7, "note": MARKER })).await?;
    session.end().await?;
    let line = the_only_error(&journal)?;
    assert!(line.contains(NOW) && line.contains("charge 7"), "{line}");
    let lines = journal.lines();
    assert!(
        lines.iter().all(|line| !line.contains(MARKER)),
        "{lines:#?}"
    );
    let reply = reply.to_string();
    assert!(
        !reply.contains("charge 7") && !reply.contains(MARKER),
        "{reply}"
    );
    Ok(())
}

/// La charge d'un `panic!` littéral est un `&'static str`, pas une
/// `String` : elle arrive au journal telle qu'écrite.
///
/// Tombe, mutations rejouées : charge lue en `String` seulement, boîte
/// passée à la place de la charge, journal retiré ou en double.
#[tokio::test]
async fn a_literal_payload_is_journaled_as_written() -> TestResult {
    let (journal, _subscribed) = Journal::on_this_thread("svarog_mcp=trace,rmcp=off");
    let workspace = Workspace::new()?;
    let mut session = Session::serve(panicking_server(&workspace)?);
    internal_error(&mut session, LATER, json!({})).await?;
    session.end().await?;
    let line = the_only_error(&journal)?;
    assert!(
        line.contains(LATER) && line.contains("charge rendue après un await"),
        "{line}"
    );
    Ok(())
}
