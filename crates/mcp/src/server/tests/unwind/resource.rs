//! Le verrou empoisonné vu par la lecture de la ressource du projet
//! (SV-156), sur le serveur aux outils qui paniquent.

use super::*;

/// Le verrou qu'une panique a empoisonné refuse aussi la lecture de la
/// ressource du projet (SV-156) : `-32603`, comme à un outil, et non un
/// projet introuvable.
///
/// Tue, mutation jouée : l'empoisonnement rendu en `-32002`, comme
/// l'absence de projet.
#[tokio::test]
async fn a_panic_under_the_project_lock_refuses_the_project_resource_too() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(panicking_server(&workspace)?);
    internal_error(&mut session, LOCKED, json!({})).await?;
    let read = json!({ "uri": "svarog://project/current" });
    let reply = within(&mut session, "resources/read", read).await?;
    session.end().await?;
    assert!(reply.get("result").is_none(), "{reply}");
    assert_eq!(reply["error"]["code"], json!(-32603), "{reply}");
    let message = reply["error"]["message"].as_str().ok_or("message absent")?;
    assert!(message.contains("empoisonné"), "{reply}");
    Ok(())
}
