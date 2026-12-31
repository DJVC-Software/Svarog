//! Le cycle de vie complet, et ce que chacun de ses quatre pas laisse sur
//! le disque.

use super::*;

/// Le critère d'acceptation du ticket : `new → save → close → open`
/// reproduit le montage. Ce que le second `open` rapporte ne vient pas de
/// la mémoire du service : le fichier l'a porté entre les deux.
#[tokio::test]
async fn a_project_created_saved_closed_and_reopened_carries_its_timeline() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = session(&workspace)?;
    success(
        &session
            .call("project_new", new_params(&path, "Cycle"))
            .await?,
    )?;
    success(&session.call("project_save", json!({})).await?)?;
    success(&session.call("project_close", json!({})).await?)?;

    let opened = session
        .call("project_open", json!({ "path": path.to_string_lossy() }))
        .await?;
    let report = success(&opened)?;
    assert_eq!(report["violations"], json!([]), "{report}");
    assert_eq!(report["violations_total"], json!(0), "{report}");
    assert_eq!(report["missing"], json!([]), "{report}");
    assert_eq!(report["missing_total"], json!(0), "{report}");
    assert_eq!(
        report["autosave_available"],
        json!(false),
        "la sauvegarde explicite a effacé la sauvegarde automatique"
    );
    success(&session.call("project_close", json!({})).await?)?;
    session.end().await?;

    let file = written(&path)?;
    assert_eq!(file["metadata"]["name"], json!("Cycle"));
    assert_eq!(
        file["timeline"]["settings"],
        json!({
            "frame_rate": "25/1",
            "resolution": [1920, 1080],
            "time_base": 48_000,
        })
    );
    Ok(())
}

/// Ce qu'un répertoire porte, trié : de quoi dire ce qu'une séquence a
/// écrit, et pas seulement ce qu'elle a écrit de prévu.
fn entries(dir: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut names = fs::read_dir(dir)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<Result<Vec<_>, Box<dyn StdError>>>()?;
    names.sort();
    Ok(names)
}

/// Un projet neuf n'écrit pas son fichier — il naît à la première
/// sauvegarde (SV-119) — mais il écrit son verrou, tout de suite : c'est la
/// première chose que fait `new_project`, et le fichier `.lock` porte dès
/// lors la déclaration de son tenant.
///
/// Le répertoire est listé en entier, pas interrogé fichier par fichier :
/// une assertion `!path.exists()` ne voit pas le verrou, et laisserait la
/// description de l'outil promettre un disque intact.
#[tokio::test]
async fn a_new_project_writes_its_lock_and_only_its_lock_before_it_is_saved() -> TestResult {
    let workspace = Workspace::new()?;
    let dir = workspace.path().join("projets");
    fs::create_dir_all(&dir)?;
    let path = dir.join("projet.svarog");
    let mut session = session(&workspace)?;
    success(
        &session
            .call("project_new", new_params(&path, "Neuf"))
            .await?,
    )?;
    assert!(!path.exists(), "{}", path.display());
    assert_eq!(entries(&dir)?, ["projet.svarog.lock"]);
    success(&session.call("project_save", json!({})).await?)?;
    assert!(path.is_file(), "{}", path.display());
    assert_eq!(entries(&dir)?, ["projet.svarog", "projet.svarog.lock"]);
    session.end().await?;
    Ok(())
}

/// Fermer sans sauvegarder ne laisse **aucune** sauvegarde automatique :
/// avec les quatre outils de ce ticket, rien n'appelle `Autosave::record`,
/// qui n'écrit qu'après une commande d'édition — et aucun outil d'édition
/// n'est livré (SV-144). La séquence `new → close` perd donc le projet, et
/// la description de `project_close` ne doit promettre nulle reprise.
#[tokio::test]
async fn closing_without_saving_leaves_no_autosave_to_recover_from() -> TestResult {
    let workspace = Workspace::new()?;
    let dir = workspace.path().join("projets");
    fs::create_dir_all(&dir)?;
    let path = dir.join("projet.svarog");
    let mut session = session(&workspace)?;
    success(
        &session
            .call("project_new", new_params(&path, "Perdu"))
            .await?,
    )?;
    success(&session.call("project_close", json!({})).await?)?;
    session.end().await?;

    // Le verrou reste, vidé : il n'est jamais effacé (`io/lock.rs`).
    assert_eq!(entries(&dir)?, ["projet.svarog.lock"]);
    Ok(())
}

/// La cadence est lue par le domaine, donc réduite par lui : `"50/2"` entre
/// et `"25/1"` s'écrit. Un second analyseur à la frontière écrirait autre
/// chose que ce que le fichier relit.
#[tokio::test]
async fn a_frame_rate_is_reduced_by_the_domain_that_reads_it() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let params = json!({
        "path": path.to_string_lossy(),
        "name": "Réduite",
        "frame_rate": "50/2",
        "resolution": { "width": 1280, "height": 720 },
    });
    let mut session = session(&workspace)?;
    success(&session.call("project_new", params).await?)?;
    success(&session.call("project_save", json!({})).await?)?;
    session.end().await?;

    assert_eq!(
        written(&path)?["timeline"]["settings"]["frame_rate"],
        "25/1"
    );
    Ok(())
}

/// Les trois outils qui n'ont rien à dire rendent un objet vide : l'absence
/// de refus est la réponse, et l'état du projet est une ressource
/// (docs/INGENIERIE.md § 2.6).
#[tokio::test]
async fn the_tools_that_have_nothing_to_report_answer_with_an_empty_object() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("projet.svarog");
    let mut session = session(&workspace)?;
    for (tool, arguments) in [
        ("project_new", new_params(&path, "Vide")),
        ("project_save", json!({})),
        ("project_close", json!({})),
    ] {
        let result = session.call(tool, arguments).await?;
        assert_eq!(success(&result)?, &json!({}), "{tool}");
    }
    session.end().await?;
    Ok(())
}

/// `project_new { tracks }` pose les pistes dans l'ordre, rend leurs
/// identifiants dans cet ordre, et les porte à l'historique en un pas
/// (SV-430).
#[tokio::test]
async fn a_new_project_with_tracks_returns_their_identifiers_in_order() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("pistes.svarog");
    let mut session = session(&workspace)?;
    let mut params = new_params(&path, "Pistes");
    params["tracks"] = json!([
        { "kind": "video", "name": "Vidéo" },
        { "kind": "audio", "name": "Voix" },
    ]);
    let created = success(&session.call("project_new", params).await?)?.clone();
    let page = success(&session.call("timeline_inspect", json!({})).await?)?.clone();
    let undo = success(&session.call("timeline_undo", json!({})).await?)?.clone();
    session.end().await?;

    let read: Vec<Value> = page["tracks"]
        .as_array()
        .ok_or("pistes absentes")?
        .iter()
        .map(|track| json!([track["track_id"], track["name"]]))
        .collect();
    let ids = &created["created_track_ids"];
    assert_eq!(
        read,
        vec![json!([ids[0], "Vidéo"]), json!([ids[1], "Voix"])]
    );
    assert_eq!(undo["undone"], json!(["batch"]), "{undo}");
    Ok(())
}

/// Les dossiers qui manquent au-dessus du projet se créent (SV-474) : le
/// verrou s'écrit au bout du chemin donné, sans appel de plus.
#[tokio::test]
async fn a_new_project_creates_the_folders_missing_above_it() -> TestResult {
    let workspace = Workspace::new()?;
    let dir = workspace.path().join("episodes").join("ep12");
    let path = dir.join("episode.svarog");
    let mut session = session(&workspace)?;
    success(
        &session
            .call("project_new", new_params(&path, "Dossiers"))
            .await?,
    )?;
    session.end().await?;
    assert_eq!(entries(&dir)?, ["episode.svarog.lock"]);
    Ok(())
}

/// Un dossier existant qui refuse l'écriture fait toujours refuser
/// `unwritable` : créer ce qui manque ne force rien.
#[cfg(unix)]
#[tokio::test]
async fn a_new_project_under_a_read_only_folder_is_refused_unwritable() -> TestResult {
    use std::os::unix::fs::PermissionsExt;

    let workspace = Workspace::new()?;
    let locked = workspace.path().join("lecture");
    fs::create_dir_all(&locked)?;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o555))?;
    let path = locked.join("ep12").join("episode.svarog");
    let mut session = session(&workspace)?;
    let code = super::refused_code(&mut session, "project_new", new_params(&path, "Non")).await;
    session.end().await?;
    fs::set_permissions(&locked, fs::Permissions::from_mode(0o755))?;
    assert_eq!(code?, "unwritable");
    assert_eq!(entries(&locked)?, Vec::<String>::new());
    Ok(())
}

/// Une piste posée par `project_new` avec `synthetic: true` se relit
/// marquée, les autres non (SV-474).
#[tokio::test]
async fn a_new_project_marks_the_tracks_it_is_told_are_synthetic() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("pistes.svarog");
    let mut session = session(&workspace)?;
    let mut params = new_params(&path, "Pistes");
    params["tracks"] = json!([
        { "kind": "video", "name": "Rendu", "synthetic": true },
        { "kind": "audio", "name": "Voix" },
    ]);
    success(&session.call("project_new", params).await?)?;
    let page = success(&session.call("timeline_inspect", json!({})).await?)?.clone();
    session.end().await?;
    let marked: Vec<&Value> = page["tracks"]
        .as_array()
        .ok_or("pistes absentes")?
        .iter()
        .map(|track| &track["synthetic"])
        .collect();
    assert_eq!(marked, [&json!(true), &json!(false)], "{page}");
    Ok(())
}
