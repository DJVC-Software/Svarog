//! Ce que les deux outils refusent, et sous quel code.
//!
//! Chaque refus est nommé par son code, jamais par la présence d'une
//! erreur : deux refus sous le même code seraient deux corrections que
//! l'agent ne distinguerait pas.

use serde_json::json;

use crate::testing::{self, Session, TestResult, Workspace};

use super::{GET, HAND_WRITTEN, SET, bench, refusal, set, success};

/// Le code et le paramètre nommé d'un appel dont on sait qu'il refuse.
async fn refused(
    session: &mut Session,
    tool: &str,
    arguments: serde_json::Value,
) -> Result<(String, serde_json::Value), Box<dyn std::error::Error>> {
    let result = session.call(tool, arguments).await?;
    let refusal = refusal(&result)?;
    let code = refusal["code"]
        .as_str()
        .ok_or_else(|| format!("code absent : {result}"))?;
    Ok((code.to_owned(), refusal["details"].clone()))
}

/// Un `path` hors racines est refusé **avant** d'être lu, donc sans que le
/// refus dise si le fichier existe.
///
/// La cible n'existe pas : c'est ce qui rend le test capable de tomber. Si
/// la garde passait après la lecture, le code serait `unreadable`, et
/// l'agent apprendrait par ce seul bit que le chemin visé n'existe pas —
/// hors de toute racine déclarée.
#[tokio::test]
async fn set_refuses_a_path_outside_the_roots_without_reading_it() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let outside = workspace.outside("absent.srt");
    assert!(!outside.exists(), "la cible n'existe pas");
    let (code, details) = refused(
        &mut session,
        SET,
        json!({
            "language": "fr",
            "mode": "sidecar",
            "path": outside.to_string_lossy(),
        }),
    )
    .await?;
    assert_eq!(code, "path_outside_roots");
    assert_eq!(details, json!({ "parameter": "path" }));
    session.end().await?;
    Ok(())
}

/// Un `path` sous une racine mais absent est un fichier illisible, et c'est
/// le refus du domaine du projet : même état, même code.
#[tokio::test]
async fn set_refuses_a_missing_file_under_a_root_as_unreadable() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let absent = workspace.path().join("absent.srt");
    let (code, _) = refused(
        &mut session,
        SET,
        json!({
            "language": "fr",
            "mode": "sidecar",
            "path": absent.to_string_lossy(),
        }),
    )
    .await?;
    assert_eq!(code, "unreadable");
    session.end().await?;
    Ok(())
}

/// Le texte se donne en clair ou par un fichier, jamais les deux et jamais
/// aucun.
///
/// La mutation : un `unwrap_or` qui privilégierait l'un des deux. Le cas
/// « les deux » passerait alors en silence, et l'agent croirait que le
/// fichier a été lu.
#[tokio::test]
async fn set_refuses_both_sources_and_neither() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let source = workspace.path().join("source.srt");
    std::fs::write(&source, HAND_WRITTEN)?;
    let mut session = bench(&workspace, &path).await?;
    let (code, details) = refused(
        &mut session,
        SET,
        json!({
            "language": "fr",
            "mode": "sidecar",
            "srt": HAND_WRITTEN,
            "path": source.to_string_lossy(),
        }),
    )
    .await?;
    assert_eq!(code, "exclusive_params");
    assert_eq!(details, json!({ "parameter": "srt" }));

    let (code, details) = refused(
        &mut session,
        SET,
        json!({ "language": "fr", "mode": "sidecar" }),
    )
    .await?;
    assert_eq!(code, "missing_source");
    assert_eq!(details, json!({ "parameter": "srt" }));
    session.end().await?;
    Ok(())
}

/// Le style est exigé sous `burn_in` et refusé sous `sidecar` : aucune
/// police n'est inventée, et un style sans effet n'est pas ignoré.
///
/// La mutation : ignorer `style` sous `sidecar`. L'agent croirait avoir
/// choisi une police que le rendu n'emploiera jamais.
#[tokio::test]
async fn set_refuses_a_style_with_sidecar_and_a_burn_in_without_one() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let (code, details) = refused(
        &mut session,
        SET,
        json!({
            "language": "fr",
            "mode": "sidecar",
            "style": { "font": "DejaVu Sans", "size": 48, "margin": 40 },
            "srt": HAND_WRITTEN,
        }),
    )
    .await?;
    assert_eq!(code, "exclusive_params");
    assert_eq!(details, json!({ "parameter": "style" }));

    let (code, details) = refused(
        &mut session,
        SET,
        json!({ "language": "fr", "mode": "burn_in", "srt": HAND_WRITTEN }),
    )
    .await?;
    assert_eq!(code, "missing_style");
    assert_eq!(details, json!({ "parameter": "style" }));
    session.end().await?;
    Ok(())
}

/// Un texte qui n'est pas du `SubRip` est refusé avec la ligne fautive, et
/// il n'entre pas dans le répertoire frère.
///
/// La mutation : sauter le jugement du domaine. Le texte serait écrit, la
/// piste attachée, et c'est le rendu qui échouerait — des minutes plus
/// tard, loin de l'appel fautif.
#[tokio::test]
async fn set_refuses_a_malformed_srt_and_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let result = session
        .call(
            SET,
            json!({
                "language": "fr",
                "mode": "sidecar",
                "srt": "1\n00:00:00,000 --> 00:00:01,000\nUn.\n\ndeux\n",
            }),
        )
        .await?;
    let refusal = refusal(&result)?;
    assert_eq!(refusal["code"], json!("invalid_subtitles"));
    assert_eq!(
        refusal["message"],
        json!("sous-titres : numéro de sous-titre attendu")
    );
    assert_eq!(refusal["details"], json!({ "line": 5 }));

    let mut sibling = path.clone().into_os_string();
    sibling.push(".d");
    let written = std::path::PathBuf::from(sibling)
        .join("subtitles")
        .join("fr.srt");
    assert!(!written.exists(), "aucun fichier laissé derrière");

    let (code, _) = refused(&mut session, GET, json!({ "language": "fr" })).await?;
    assert_eq!(code, "unknown_subtitles", "aucune piste attachée non plus");
    session.end().await?;
    Ok(())
}

/// Une étiquette hors du sous-ensemble admis est refusée par son propre
/// code, avec la phrase du domaine ; `script`, que le ticket nommait, est
/// hors schéma et refusé par le routeur.
#[tokio::test]
async fn set_refuses_a_forged_tag_and_a_field_outside_the_schema() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    let (code, details) = refused(
        &mut session,
        SET,
        json!({ "language": "xx-YY-zz", "mode": "sidecar", "srt": HAND_WRITTEN }),
    )
    .await?;
    assert_eq!(code, "invalid_language");
    assert_eq!(details, json!({ "parameter": "language" }));

    let (code, _) = refused(
        &mut session,
        SET,
        json!({
            "language": "sr-Cyrl",
            "script": "Cyrl",
            "mode": "sidecar",
            "srt": HAND_WRITTEN,
        }),
    )
    .await?;
    assert_eq!(code, "invalid_params", "script n'est pas livré");
    session.end().await?;
    Ok(())
}

/// Une langue jamais attachée n'a rien à rendre — ce n'est pas un `.srt`
/// vide —, et le refus nomme le paramètre **de cet outil-ci**.
///
/// La mutation : rendre une chaîne vide. Une piste absente et une piste
/// vide se confondraient, et l'agent croirait avoir attaché quelque chose.
/// La seconde : fixer `"parameter"` en dur dans `unknown_subtitles`. Le
/// même refus est rendu par `render_start`, dont le champ s'appelle
/// `subtitle_language`, et `render/tests/subtitles.rs` en tient l'autre
/// moitié.
#[tokio::test]
async fn get_refuses_a_language_that_was_never_set() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = bench(&workspace, &path).await?;
    success(&set(&mut session, "fr", HAND_WRITTEN).await?)?;
    let (code, details) = refused(&mut session, GET, json!({ "language": "sr-Latn" })).await?;
    assert_eq!(code, "unknown_subtitles");
    assert_eq!(
        details,
        json!({ "language": "sr-Latn", "parameter": "language" })
    );
    session.end().await?;
    Ok(())
}

/// Sans projet ouvert, il n'y a ni fichier où écrire ni piste à lire : les
/// deux outils rendent le refus du service, et non une piste inconnue.
///
/// **Le `path` compte autant que le texte en clair.** La lecture du fichier
/// vient après `project()` : sans cet ordre, un `path` sous racine mais
/// absent rendrait `unreadable` — l'agent corrigerait un chemin qui n'est
/// pas le problème —, et l'outil toucherait le disque pour un appel qui ne
/// pouvait pas aboutir. C'est le raisonnement de `render_start`, qui ne
/// sonde pas ffmpeg avant d'avoir un projet.
///
/// La mutation : remettre la lecture en première instruction. La troisième
/// assertion tombe seule ; les deux premières sont indifférentes.
#[tokio::test]
async fn both_tools_refuse_without_an_open_project() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    let (code, _) = refused(
        &mut session,
        SET,
        json!({ "language": "fr", "mode": "sidecar", "srt": HAND_WRITTEN }),
    )
    .await?;
    assert_eq!(code, "no_project");
    let (code, _) = refused(&mut session, GET, json!({ "language": "fr" })).await?;
    assert_eq!(code, "no_project");

    let absent = workspace.path().join("absent.srt");
    assert!(!absent.exists(), "la cible n'existe pas");
    let (code, _) = refused(
        &mut session,
        SET,
        json!({
            "language": "fr",
            "mode": "sidecar",
            "path": absent.to_string_lossy(),
        }),
    )
    .await?;
    assert_eq!(
        code, "no_project",
        "le projet fermé se dit avant que le fichier soit ouvert"
    );
    session.end().await?;
    Ok(())
}
