//! Jamais deux fois la même phrase : ce que le faux moteur compte.

use std::sync::atomic::Ordering;

use svarog_speech::Provider;

use super::*;
use crate::speech::SynthesizerUnavailable;

/// La même phrase redemandée n'appelle pas le moteur : le fichier rangé
/// est repris, réimporté sous le même média, et la réponse le dit.
#[tokio::test]
async fn the_same_phrase_asked_twice_is_paid_once() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let first = success(&synthesize(&mut session, "Dobar dan", SERBIAN, None).await?)?.clone();
    let again = success(&synthesize(&mut session, "Dobar dan", SERBIAN, None).await?)?.clone();
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;

    assert_eq!(fake.synthesized(), 1, "le moteur n'est appelé qu'une fois");
    assert_eq!(again["reused"], json!(true), "{again}");
    assert_eq!(again["cost"], Value::Null, "{again}");
    assert_eq!(again["media_id"], first["media_id"]);
    assert_eq!(again["path"], first["path"]);
    assert_eq!(again["duration"], first["duration"]);
    assert_eq!(
        listed["media"].as_array().map(Vec::len),
        Some(1),
        "{listed}"
    );
    Ok(())
}

/// Une autre voix ou une autre vitesse est une autre phrase, et se paie ;
/// la vitesse par défaut écrite en toutes lettres est la même.
#[tokio::test]
async fn another_voice_or_speed_calls_the_engine_again() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let plain = success(&synthesize(&mut session, "Dobar dan", SERBIAN, None).await?)?.clone();
    let faster =
        success(&synthesize(&mut session, "Dobar dan", SERBIAN, Some("11/10")).await?)?.clone();
    let french = success(&synthesize(&mut session, "Dobar dan", FRENCH, None).await?)?.clone();
    let written =
        success(&synthesize(&mut session, "Dobar dan", SERBIAN, Some("1/1")).await?)?.clone();
    session.end().await?;

    assert_eq!(fake.synthesized(), 3);
    for paid in [&plain, &faster, &french] {
        assert_eq!(paid["reused"], json!(false), "{paid}");
    }
    assert_ne!(faster["media_id"], plain["media_id"]);
    assert_ne!(french["media_id"], plain["media_id"]);
    assert_ne!(french["media_id"], faster["media_id"]);
    assert_eq!(written["reused"], json!(true), "{written}");
    assert_eq!(written["media_id"], plain["media_id"]);
    Ok(())
}

/// Une phrase rangée se reprend d'une session à l'autre, et sans le
/// moteur : hors ligne, sa fabrique ne tourne même pas.
#[tokio::test]
async fn a_phrase_shelved_by_a_previous_session_is_reused_offline() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut first = opened(&workspace, &fake).await?;
    let said = success(&synthesize(&mut first, "Dobar dan", SERBIAN, None).await?)?.clone();
    success(&first.call("project_save", json!({})).await?)?;
    success(&first.call("project_close", json!({})).await?)?;
    first.end().await?;

    // Le même moteur — l'empreinte le nomme —, mais hors ligne.
    let faux = Provider::Other("faux".to_owned());
    let offline = SynthesizerUnavailable::Offline {
        provider: faux.clone(),
        variable: "SVAROG_OFFLINE",
    };
    let (engine, builds) = testing::refusing(faux, offline);
    let mut second = session(&workspace, engine)?;
    let opened = json!({ "path": project(&workspace).to_string_lossy() });
    success(&second.call("project_open", opened).await?)?;
    let again = success(&synthesize(&mut second, "Dobar dan", SERBIAN, None).await?)?.clone();
    second.end().await?;

    assert_eq!(again["reused"], json!(true), "{again}");
    assert_eq!(again["media_id"], said["media_id"]);
    assert_eq!(
        builds.load(Ordering::SeqCst),
        0,
        "la fabrique n'a pas tourné"
    );
    assert_eq!(fake.synthesized(), 1);
    Ok(())
}
