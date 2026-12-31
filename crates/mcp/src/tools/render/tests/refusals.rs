//! Ce que les trois outils refusent, et sous quel code.
//!
//! Rien ici ne lance de rendu : ces tests tournent sur un poste sans
//! ffmpeg, dont le moteur de `crate::testing::server` refuse de construire
//! sa file — sauf ceux qui ont besoin d'une vraie file pour éprouver ce
//! qu'elle ignore.

use std::sync::Arc;

use serde_json::json;

use crate::testing::{self, Session, TestResult, Workspace};

use super::{CANCEL, Outcome, START, STATUS, Script, bench, finished, refusal, scripted, success};

/// Une session sur le serveur de production : projet fermé, et un moteur
/// de rendu qui ne trouvera jamais ffmpeg.
fn session(workspace: &Workspace) -> Result<Session, Box<dyn std::error::Error>> {
    Ok(Session::serve(testing::server(workspace.path())?))
}

/// Les deux refus qu'un `render_id` peut recevoir ne disent pas la même
/// chose et ne demandent pas la même correction : une forme à réécrire,
/// ou un rendu que la file ne connaît pas — jamais soumis, ou oublié.
/// Router le `None` de la file vers `invalid_id` ferait corriger à
/// l'agent une forme qui était juste.
#[tokio::test]
async fn a_malformed_render_id_is_invalid_id_and_a_well_formed_unknown_one_is_unknown_render()
-> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    for written in ["abc", "007", " 7", "", "-1", "1_000"] {
        let refused = session
            .call(STATUS, json!({ "render_id": written }))
            .await?;
        assert_eq!(refusal(&refused)?["code"], json!("invalid_id"), "{written}");
        let refused = session
            .call(CANCEL, json!({ "render_id": written }))
            .await?;
        assert_eq!(refusal(&refused)?["code"], json!("invalid_id"), "{written}");
    }
    session.end().await?;

    // Bien formé, et pourtant inconnu : c'est la file qui le dit, pas la
    // grammaire. Il faut donc une vraie file pour l'éprouver.
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let refused = session
        .call(STATUS, json!({ "render_id": "999999" }))
        .await?;
    let refused = refusal(&refused)?;
    assert_eq!(refused["code"], json!("unknown_render"), "{refused}");
    assert_eq!(
        refused["details"]["render_id"],
        json!("999999"),
        "{refused}"
    );
    let refused = session
        .call(CANCEL, json!({ "render_id": "999999" }))
        .await?;
    assert_eq!(
        refusal(&refused)?["code"],
        json!("unknown_render"),
        "{refused}"
    );
    session.end().await?;
    Ok(())
}

/// Les bornes et la valeur par défaut de `limit` sont dans le schéma
/// publié, pas seulement dans une phrase : un client qui valide refuse
/// chez lui au lieu de se faire refuser au retour (ADR 0007). Les trois
/// nombres sont écrits ici, jamais importés de `params` : asserter contre
/// la constante que le code lit laisserait passer un maximum abaissé
/// pendant que la description continuerait d'annoncer l'ancien.
#[tokio::test]
async fn the_published_schema_declares_the_bounds_and_the_default_of_limit() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let tools = session.tools().await?;
    session.end().await?;

    let listed = tools
        .iter()
        .find(|tool| tool["name"] == json!("render_status"))
        .ok_or("render_status n'est pas publié")?;
    let limit = &listed["inputSchema"]["properties"]["limit"];
    assert_eq!(limit["minimum"], json!(1), "{limit}");
    assert_eq!(limit["maximum"], json!(50), "{limit}");
    assert_eq!(limit["default"], json!(25), "{limit}");
    let published = listed["description"].as_str().unwrap_or_default();
    assert!(published.contains("de 1 à 50 rendus"), "{published}");
    assert!(published.contains("25 par défaut"), "{published}");
    Ok(())
}

/// Une limite hors bornes est un refus, jamais un rabattement silencieux
/// (ADR 0007) : rabattre rendrait une page que l'agent croirait complète.
/// Un curseur forgé a son propre code, distinct de celui d'un identifiant.
#[tokio::test]
async fn an_out_of_bounds_limit_and_a_forged_cursor_are_refused_by_their_own_code() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    for limit in [0, 51, 1_000] {
        let refused = session.call(STATUS, json!({ "limit": limit })).await?;
        let refused = refusal(&refused)?;
        assert_eq!(refused["code"], json!("invalid_limit"), "{limit}");
        assert_eq!(refused["details"]["maximum"], json!(50), "{refused}");
    }
    for forged in ["7", "r:", "r:007", "x:1", "r:abc", ""] {
        let refused = session.call(STATUS, json!({ "cursor": forged })).await?;
        assert_eq!(
            refusal(&refused)?["code"],
            json!("invalid_cursor"),
            "{forged}"
        );
    }
    session.end().await?;
    Ok(())
}

/// Un `render_id` désigne un rendu, une page en désigne plusieurs : les
/// demander ensemble est une contradiction, que le schéma ne sait pas
/// exprimer. Les ignorer en silence laisserait croire à l'agent qu'ils ont
/// eu un effet.
///
/// Le refus a son propre code, et non `invalid_params` : celui-ci est la
/// forme du refus de schéma réécrit, que `server/tests/calls.rs` garde —
/// annonce « paramètres hors schéma : » et `details` nul. Les deux
/// assertions de forme sont ici pour que ce refus ne puisse pas y
/// retomber.
#[tokio::test]
async fn limit_and_cursor_are_refused_beside_a_render_id_under_their_own_code() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let named = [
        (json!({ "render_id": "1", "limit": 10 }), "limit"),
        (json!({ "render_id": "1", "cursor": "r:1" }), "cursor"),
    ];
    for (params, parameter) in named {
        let refused = session.call(STATUS, params).await?;
        let refused = refusal(&refused)?;
        assert_eq!(refused["code"], json!("exclusive_params"), "{refused}");
        assert_eq!(
            refused["details"]["parameter"],
            json!(parameter),
            "{refused}"
        );
        // Ni l'une ni l'autre des deux marques du refus de schéma.
        assert_ne!(refused["details"], json!(null), "{refused}");
        let message = refused["message"].as_str().unwrap_or_default();
        assert!(
            !message.starts_with("paramètres hors schéma : "),
            "{message}"
        );
    }
    session.end().await?;
    Ok(())
}

/// L'état ne sonde jamais le poste : sur un serveur où rien n'a été
/// soumis, la réponse est « aucun rendu », ce qui est vrai, et non
/// « ffmpeg manque », qui répondrait à une question que personne n'a
/// posée.
#[tokio::test]
async fn render_status_lists_nothing_before_any_submission_without_looking_for_ffmpeg() -> TestResult
{
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let listed = session.call(STATUS, json!({})).await?;
    let page = success(&listed)?;
    assert_eq!(page["renders"], json!([]), "{page}");
    assert_eq!(page["next_cursor"], json!(null), "{page}");
    session.end().await?;
    Ok(())
}

/// Aucune file construite, et pourtant un rendu nommé : les deux outils
/// refusent par `unknown_render`, et non par `no_ffmpeg`. C'est la seconde
/// moitié de la promesse « l'état et l'arrêt ne construisent jamais rien »
/// — la première, la liste vide, est ci-dessus —, et la seule qui morde
/// sur `render_cancel`, dont aucun appel n'observait jusqu'ici un moteur
/// qui n'a rien bâti : rendre une page vide, ou aller chercher ffmpeg,
/// passerait sans elle.
#[tokio::test]
async fn a_named_render_on_a_server_with_no_queue_is_unknown_not_missing_ffmpeg() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    for tool in [STATUS, CANCEL] {
        let refused = session.call(tool, json!({ "render_id": "5" })).await?;
        let refused = refusal(&refused)?;
        assert_eq!(refused["code"], json!("unknown_render"), "{tool} {refused}");
        assert_eq!(refused["details"]["render_id"], json!("5"), "{refused}");
    }
    session.end().await?;
    Ok(())
}

/// Lancer, en revanche, cherche ffmpeg : c'est le premier rendu demandé
/// qui dit qu'il manque, sous le code de l'adaptateur et la cause en
/// détails — comme c'est le premier import qui le dit pour les médias.
#[tokio::test]
async fn starting_a_render_on_a_station_without_ffmpeg_is_refused_with_its_cause() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Rendu",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    let sortie = workspace.path().join("sortie.mp4");
    let refused = session
        .call(
            START,
            json!({ "output": sortie.to_string_lossy(), "preset": "youtube_1080p" }),
        )
        .await?;
    let refused = refusal(&refused)?;
    assert_eq!(refused["code"], json!("no_ffmpeg"), "{refused}");
    assert_eq!(
        refused["details"]["reason"],
        json!("not_found"),
        "{refused}"
    );
    session.end().await?;
    Ok(())
}

/// Un projet fermé se refuse avant que le poste ne soit sondé : c'est le
/// refus utile, et l'agent n'attend pas plusieurs secondes pour
/// l'apprendre. Sonder d'abord rendrait `no_ffmpeg` à qui n'a pas ouvert
/// de projet.
#[tokio::test]
async fn starting_a_render_without_an_open_project_is_refused_before_ffmpeg_is_looked_for()
-> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    // Une sortie sous la racine du test : le refus mesuré est bien celui de
    // l'état, et non celui de la borne des chemins (SV-164).
    let sortie = workspace.path().join("sortie.mp4");
    let refused = session
        .call(
            START,
            json!({ "output": sortie.to_string_lossy(), "preset": "youtube_1080p" }),
        )
        .await?;
    assert_eq!(refusal(&refused)?["code"], json!("no_project"), "{refused}");
    session.end().await?;
    Ok(())
}

/// La garde des chemins tombe avant la lecture de l'état : projet fermé, une
/// sortie hors racine rend `path_outside_roots` et non `no_project`.
#[tokio::test]
async fn render_start_outside_the_roots_is_refused_before_the_project_is_read() -> TestResult {
    let workspace = Workspace::new()?;
    let dehors = workspace.outside("sortie.mp4");
    let mut session = session(&workspace)?;
    let refused = session
        .call(
            START,
            json!({ "output": dehors.to_string_lossy(), "preset": "youtube_1080p" }),
        )
        .await?;
    let refused = refusal(&refused)?;
    assert_eq!(refused["code"], json!("path_outside_roots"), "{refused}");
    assert_eq!(
        refused["details"]["parameter"],
        json!("output"),
        "{refused}"
    );
    session.end().await?;
    Ok(())
}

/// Et avant la file : projet ouvert sur un poste sans ffmpeg, le refus reste
/// celui du chemin. Sonder d'abord rendrait `no_ffmpeg` à qui a d'abord une
/// sortie à corriger — et l'aurait fait attendre plusieurs secondes.
#[tokio::test]
async fn render_start_outside_the_roots_never_probes_the_machine() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Rendu",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 1080 },
    });
    success(&session.call("project_new", params).await?)?;
    let dehors = workspace.outside("sortie.mp4");
    let refused = session
        .call(
            START,
            json!({ "output": dehors.to_string_lossy(), "preset": "youtube_1080p" }),
        )
        .await?;
    let refused = refusal(&refused)?;
    assert_eq!(refused["code"], json!("path_outside_roots"), "{refused}");
    session.end().await?;
    assert!(!dehors.exists(), "{}", dehors.display());
    Ok(())
}
