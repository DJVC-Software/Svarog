//! Ce que les quatre outils refusent, et sous quel code : ce à quoi l'agent
//! réagit.
//!
//! Deux d'entre eux mesurent un **ordre** et non un code : « un chemin hors
//! racine est refusé avant tout accès au chemin visé »
//! (docs/INGENIERIE.md § 7). Le témoin est le fichier de verrou, que le
//! service prend avant tout le reste — et qu'une garde posée trop tard
//! aurait déjà écrit dehors.
//!
//! Ce qu'un fichier de projet a le droit de **nommer** est dans `bounds`.

use super::*;

/// Un seul projet par serveur : en ouvrir un second sans fermer le premier
/// rendrait son verrou et perdrait ce qui n'a pas été sauvegardé.
#[tokio::test]
async fn a_second_project_is_refused_while_one_is_open() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let first = new_params(&workspace.path().join("un.svarog"), "Un");
    success(&session.call("project_new", first).await?)?;
    let second = new_params(&workspace.path().join("deux.svarog"), "Deux");
    assert_eq!(
        refused_code(&mut session, "project_new", second).await?,
        "already_open"
    );
    session.end().await?;
    Ok(())
}

/// `project_open` porte le même refus dans sa description publiée, et c'est
/// un chemin distinct du précédent : le refus tombe avant que le fichier ne
/// soit touché, donc un chemin qui n'existe pas rend `already_open` et non
/// `unreadable`. L'ordre est le contrat — l'agent apprend qu'il doit
/// fermer, pas que son fichier est mauvais.
#[tokio::test]
async fn opening_a_second_project_is_refused_before_its_file_is_read() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let first = new_params(&workspace.path().join("un.svarog"), "Un");
    success(&session.call("project_new", first).await?)?;
    let absent = workspace.path().join("jamais-écrit.svarog");
    let arguments = json!({ "path": absent.to_string_lossy() });
    assert_eq!(
        refused_code(&mut session, "project_open", arguments).await?,
        "already_open"
    );
    session.end().await?;
    Ok(())
}

/// Sans projet ouvert, il n'y a ni fichier où écrire ni éditeur à qui
/// parler : l'agent apprend que son modèle de l'état est faux.
#[tokio::test]
async fn saving_without_an_open_project_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    assert_eq!(
        refused_code(&mut session, "project_save", json!({})).await?,
        "no_project"
    );
    session.end().await?;
    Ok(())
}

/// Fermer ce qui n'est pas ouvert n'est pas une opération sans effet : la
/// croire aboutie laisserait l'agent penser qu'il a fermé un projet.
#[tokio::test]
async fn closing_without_an_open_project_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    assert_eq!(
        refused_code(&mut session, "project_close", json!({})).await?,
        "no_project"
    );
    session.end().await?;
    Ok(())
}

/// Un fichier qui n'est pas là se dit tel, avec le code du domaine.
#[tokio::test]
async fn opening_a_file_that_is_not_there_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let absent = workspace.path().join("absent.svarog");
    let mut session = session(&workspace)?;
    let arguments = json!({ "path": absent.to_string_lossy() });
    assert_eq!(
        refused_code(&mut session, "project_open", arguments).await?,
        "unreadable"
    );
    session.end().await?;
    Ok(())
}

/// Ce que le schéma ne sait pas dire, l'outil le refuse par son propre
/// code, et nomme le paramètre fautif (ADR 0007).
#[tokio::test]
async fn a_frame_rate_that_is_not_a_fraction_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Décimale",
        "frame_rate": "23.976",
        "resolution": { "width": 1920, "height": 1080 },
    });
    let result = session.call("project_new", params).await?;
    let refused = refusal(&result)?;
    assert_eq!(refused["code"], json!("invalid_frame_rate"), "{refused}");
    assert_eq!(refused["details"]["parameter"], json!("frame_rate"));
    assert_eq!(
        refused["message"],
        json!("« 23.976 » n'est pas une fraction num/den")
    );
    session.end().await?;
    Ok(())
}

/// Une dimension nulle est une règle du domaine, pas de la frontière : son
/// code est celui de la table de `timeline`.
#[tokio::test]
async fn a_zero_dimension_is_refused_by_the_domain() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Plate",
        "frame_rate": "25/1",
        "resolution": { "width": 1920, "height": 0 },
    });
    assert_eq!(
        refused_code(&mut session, "project_new", params).await?,
        "zero_resolution"
    );
    session.end().await?;
    Ok(())
}

/// Un outil sans paramètre en a quand même un schéma : un champ inconnu est
/// refusé, pas ignoré (ADR 0007).
#[tokio::test]
async fn a_parameter_that_no_tool_takes_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let arguments = json!({ "force": true });
    assert_eq!(
        refused_code(&mut session, "project_save", arguments).await?,
        "invalid_params"
    );
    session.end().await?;
    Ok(())
}

/// Le verrou est le premier accès disque de `project_new` : une garde posée
/// après `new_project` aurait déjà écrit un `.lock` hors racine. Le
/// répertoire visé existe — c'est le répertoire temporaire du système —,
/// donc le verrou s'y créerait sans peine.
#[tokio::test]
async fn project_new_outside_the_roots_writes_no_lock() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let dehors = workspace.outside("neuf.svarog");
    let parent = dehors.parent().ok_or("la cible n'a pas de répertoire")?;
    // L'oracle : le répertoire visé accepte bien une écriture.
    assert!(parent.is_dir(), "{}", parent.display());
    assert_eq!(
        refused_code(&mut session, "project_new", new_params(&dehors, "Dehors")).await?,
        "path_outside_roots"
    );
    session.end().await?;
    assert!(!lock_of(&dehors).exists(), "{}", lock_of(&dehors).display());
    assert!(!dehors.exists(), "{}", dehors.display());
    Ok(())
}

/// `project_open` prend lui aussi son verrou avant de lire, et rien ne doit
/// être ouvert : le `project_save` qui suit le dit.
///
/// Le fichier visé est un vrai projet, copié hors racine : sans lui, le
/// refus pourrait venir de son absence et non de la borne.
#[tokio::test]
async fn project_open_outside_the_roots_opens_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let dedans = workspace.path().join("dedans.svarog");
    success(
        &session
            .call("project_new", new_params(&dedans, "Dedans"))
            .await?,
    )?;
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;
    let dehors = workspace.outside("réel.svarog");
    fs::copy(&dedans, &dehors)?;
    // L'oracle : le fichier copié est bien un projet lisible.
    written(&dehors)?;

    let arguments = json!({ "path": dehors.to_string_lossy() });
    assert_eq!(
        refused_code(&mut session, "project_open", arguments).await?,
        "path_outside_roots"
    );
    assert_eq!(
        refused_code(&mut session, "project_save", json!({})).await?,
        "no_project"
    );
    session.end().await?;
    assert!(!lock_of(&dehors).exists(), "{}", lock_of(&dehors).display());
    let _ = fs::remove_file(&dehors);
    Ok(())
}

/// Le fichier de verrou que le service poserait à côté de `path`.
fn lock_of(path: &Path) -> PathBuf {
    let mut lock = path.to_path_buf().into_os_string();
    lock.push(".lock");
    PathBuf::from(lock)
}
