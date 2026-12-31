//! Ce que `subtitle_language` refuse, et sous quel code.
//!
//! Les deux refus disent la même chose de deux façons : la piste n'est pas
//! là, ou l'étiquette n'en est pas une. Ce qui se mesure ici en plus du
//! code, c'est le **nom du paramètre** que le refus rend —
//! `subtitle_language`, celui que cet outil-ci publie, et non le `language`
//! de `subtitles_get`.

use std::sync::Arc;

use serde_json::json;

use super::super::{Outcome, START, Script, bench, finished, refusal, scripted};
use super::attach;
use crate::testing::{TestResult, Workspace};

/// Une langue bien formée que le projet n'attache pas est refusée, et rien
/// n'est mis en file.
///
/// La mutation : rendre `None` en silence. L'agent obtiendrait un
/// `render_id`, attendrait, et découvrirait à la fin un fichier sans les
/// sous-titres qu'il croyait avoir demandés.
#[tokio::test]
async fn render_start_refuses_an_unattached_language() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    attach(&mut session, "sr-Latn").await?;

    let path = workspace.path().join("absent.mp4");
    let refused = session
        .call(
            START,
            json!({
                "output": path.to_string_lossy(),
                "preset": "youtube_1080p",
                "subtitle_language": "sr-Cyrl",
            }),
        )
        .await?;
    let refusal = refusal(&refused)?;
    assert_eq!(refusal["code"], json!("unknown_subtitles"), "{refused}");
    assert_eq!(
        refusal["details"],
        json!({ "language": "sr-Cyrl", "parameter": "subtitle_language" }),
        "le refus nomme le champ que cet outil-ci publie"
    );
    session.end().await?;

    assert_eq!(script.started(), 0, "rien n'a été mis en file");
    Ok(())
}

/// Une étiquette malformée est refusée par sa forme, et le refus nomme
/// `subtitle_language` — le champ de `render_start`, et non le `language`
/// de `subtitles_get`.
///
/// **La mutation qu'il tue** : `language::read(written, "language")` dans
/// `render/params.rs`. Rien d'autre ne la voyait : le test de
/// `tools/language.rs` passe le littéral à la porte et lui redemande le
/// même littéral, donc son vérificateur porte la constante de l'appel et
/// ne mesure aucun appelant.
#[tokio::test]
async fn render_start_names_its_own_parameter_when_the_tag_is_malformed() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let path = workspace.path().join("malformé.mp4");
    let refused = session
        .call(
            START,
            json!({
                "output": path.to_string_lossy(),
                "preset": "youtube_1080p",
                "subtitle_language": "sr_Latn",
            }),
        )
        .await?;
    let refusal = refusal(&refused)?;
    assert_eq!(refusal["code"], json!("invalid_language"), "{refused}");
    assert_eq!(
        refusal["details"],
        json!({ "parameter": "subtitle_language" })
    );
    session.end().await?;

    assert_eq!(script.started(), 0, "rien n'a été mis en file");
    Ok(())
}
