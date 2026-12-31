//! `media_import` : ce qu'un import rend, ce qu'il ne refait pas, et ce
//! qu'il refuse.

use super::*;

/// Le critère d'acceptation du ticket : une fixture importée par le
/// protocole, décrite par ce que la sonde en a dit.
///
/// La 4K est choisie pour `proxy_scheduled` : la politique par défaut
/// demande un proxy au-delà de 1080 lignes (docs/INGENIERIE.md § 4.3), et
/// l'import ne rend qu'une fois le proxy écrit.
#[tokio::test]
async fn an_imported_medium_is_described_by_its_probe_and_gets_its_proxy() -> TestResult {
    let Some(media) = fixture("testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let result = import(&mut session, &media).await?;
    let report = success(&result)?;
    session.end().await?;

    assert_eq!(report["proxy_scheduled"], json!(true), "{report}");
    let info = &report["info"];
    assert_eq!(info["duration_display"], json!("00:00:05.000"), "{info}");
    assert_eq!(info["streams"][0]["kind"], json!("video"), "{info}");
    assert_eq!(info["streams"][0]["height"], json!(2160), "{info}");
    assert_eq!(info["streams"][0]["frame_rate"], json!("25/1"), "{info}");
    assert_eq!(info["streams"][1]["kind"], json!("audio"), "{info}");
    // L'identifiant est une chaîne décimale, jamais un nombre JSON
    // (ADR 0007) : un client JavaScript perdrait la précision au-delà de
    // 2^53.
    assert!(report["media_id"].is_string(), "{report}");
    Ok(())
}

/// Le même contenu importé deux fois est un seul média : c'est l'empreinte
/// qui identifie (SV-064), et l'agent qui réimporte par mégarde ne
/// dédouble pas son catalogue.
#[tokio::test]
async fn the_same_content_imported_twice_keeps_its_identifier() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let first = imported_id(&import(&mut session, &media).await?)?;
    let again = imported_id(&import(&mut session, &media).await?)?;
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;

    assert_eq!(first, again);
    assert_eq!(
        listed["media"].as_array().map(Vec::len),
        Some(1),
        "{listed}"
    );
    Ok(())
}

/// Un import qui échoue est un refus nommé, jamais une panique — et il
/// nomme la chaîne entière : `media`, le projet qui n'a pas pu importer ;
/// `import`, le domaine des médias qui a refusé ce fichier-là ;
/// `not_found`, ce qui a vraiment refusé. Chaque enveloppe est celle d'un
/// domaine (`Error::Media` de `project`, `Error::Import` de `media`) et
/// l'ADR 0007 les porte toutes sous `source` : c'est au bout que l'agent
/// lit quoi corriger.
#[tokio::test]
async fn importing_a_file_that_is_not_there_is_a_named_refusal() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let absent = workspace.path().join("aucun.mp4");
    let result = import(&mut session, &absent).await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("media"), "{refused}");
    let wrapped = &refused["details"]["source"];
    assert_eq!(wrapped["code"], json!("import"), "{refused}");
    assert_eq!(
        wrapped["details"]["source"]["code"],
        json!("not_found"),
        "{refused}"
    );
    Ok(())
}

/// Sans projet ouvert, il n'y a pas d'index où inscrire un média : le
/// refus le dit, plutôt que d'importer dans un index que la prochaine
/// ouverture jetterait.
#[tokio::test]
async fn importing_without_an_open_project_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    // Sous la racine du test : le refus mesuré est celui de l'état, pas
    // celui de la borne des chemins (SV-164).
    let result = import(&mut session, &workspace.path().join("clip.mp4")).await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("no_project"), "{refused}");
    Ok(())
}

/// La garde des chemins tombe **avant** le service : sans projet ouvert, un
/// chemin hors racine rend `path_outside_roots` et non `no_project`. C'est
/// la preuve d'ordre la moins chère — le service n'est pas atteint, donc
/// ffprobe ne peut pas avoir été lancé.
///
/// Le fichier visé existe : sans cela le refus pourrait venir de son
/// absence, et la sonde rendrait `not_found` ou `unsupported`.
#[tokio::test]
async fn media_import_outside_the_roots_never_reaches_the_service() -> TestResult {
    let workspace = Workspace::new()?;
    let dehors = workspace.outside("média.mp4");
    std::fs::write(&dehors, b"ce ne sont pas des trames")?;
    assert!(dehors.is_file(), "{}", dehors.display());

    let mut closed = session(&workspace)?;
    let refused = refusal(&import(&mut closed, &dehors).await?)?.clone();
    closed.end().await?;
    assert_eq!(refused["code"], json!("path_outside_roots"), "{refused}");
    assert_eq!(refused["details"]["parameter"], json!("path"), "{refused}");

    // Et projet ouvert, le même refus : ni `not_found`, ni `unsupported`.
    let mut opened = opened(&workspace).await?;
    let refused = refusal(&import(&mut opened, &dehors).await?)?.clone();
    opened.end().await?;
    assert_eq!(refused["code"], json!("path_outside_roots"), "{refused}");
    let _ = std::fs::remove_file(&dehors);
    Ok(())
}

/// Les racines ne bornent pas le cache : il vit hors d'elles par
/// construction (`testing.rs`), et un import réussit quand même. Le
/// soumettre à la borne casserait le serveur dès que son cache est ailleurs
/// que sous le répertoire courant.
///
/// **Ce test se saute sans fixtures**, et il ne garde alors rien : il
/// observe la règle *de bout en bout* quand il tourne, pas partout. Ce qui
/// la garde sans condition, sur tout poste, est
/// `roots::tests::the_cache_falls_under_no_declared_root`, qui n'a besoin
/// d'aucun média.
#[tokio::test]
async fn the_cache_is_not_bound_by_the_roots() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let described = session
        .call("media_info", json!({ "media_id": id }))
        .await?;
    let described = success(&described)?.clone();
    session.end().await?;
    // La vignette est produite par le cache, hors de toute racine, et elle
    // se relit : c'est l'exclusion, observée de bout en bout.
    assert_eq!(described["thumbnail"], json!("attached"), "{described}");
    Ok(())
}
