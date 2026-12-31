//! Ce que `speech_synthesize` refuse, et ce que chaque refus épargne : le
//! moteur n'est appelé — sa fabrique ne tourne — que pour une requête
//! juste, sur un projet ouvert.

use std::fs;
use std::sync::atomic::Ordering;

use svarog_speech::{Error as SpeechError, Provider};

use super::*;
use crate::speech::SynthesizerUnavailable;
use crate::tools::paths::tests::link_to;

/// Le code d'un refus, et ses détails.
fn code_and_details(result: &Value) -> Result<(Value, Value), Box<dyn StdError>> {
    let refused = refusal(result)?;
    Ok((refused["code"].clone(), refused["details"].clone()))
}

#[tokio::test]
async fn without_an_open_project_nothing_is_said() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (engine, builds) = testing::speaking(&fake);
    let mut session = session(&workspace, engine)?;
    let result = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    session.end().await?;

    assert_eq!(code_and_details(&result)?.0, json!("no_project"));
    assert_eq!(builds.load(Ordering::SeqCst), 0);
    assert_eq!(fake.synthesized(), 0);
    Ok(())
}

#[tokio::test]
async fn an_empty_text_is_refused_before_the_engine() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let result = synthesize(&mut session, " \n\t", SERBIAN, None).await?;
    session.end().await?;

    assert_eq!(code_and_details(&result)?.0, json!("empty_text"));
    assert_eq!(fake.synthesized(), 0);
    Ok(())
}

/// Un décimal, un mot, une fraction négative, un dénominateur nul, une
/// vitesse nulle : `invalid_speed`, le paramètre nommé, rien de payé.
#[tokio::test]
async fn a_badly_written_speed_is_refused_by_invalid_speed() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    for written in ["1.1", "vite", "-1/2", "1/0", "0/1"] {
        let result = synthesize(&mut session, "Dobar dan", SERBIAN, Some(written)).await?;
        let (code, details) = code_and_details(&result)?;
        assert_eq!(code, json!("invalid_speed"), "{written} : {result}");
        assert_eq!(details, json!({ "parameter": "speed" }), "{written}");
    }
    session.end().await?;
    assert_eq!(fake.synthesized(), 0);
    Ok(())
}

/// Une voix que le moteur ne connaît pas est refusée par lui, comme le
/// service la refuse : rien n'est rangé, rien n'est importé.
#[tokio::test]
async fn an_unknown_voice_is_refused_by_the_engine_and_nothing_is_kept() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let result = synthesize(&mut session, "Dobar dan", "aucune", None).await?;
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;

    let (code, details) = code_and_details(&result)?;
    assert_eq!(code, json!("service_refused"), "{result}");
    assert_eq!(details, json!({ "provider": "other", "status": 404 }));
    assert_eq!(fake.synthesized(), 1, "le moteur a été joint");
    assert_eq!(files(&workspace.path().join("voix"))?, Vec::<String>::new());
    assert_eq!(listed["media"], json!([]), "{listed}");
    Ok(())
}

/// Le serveur de production quand rien n'est posé : Piper, que ce binaire
/// ne livre pas. Les deux outils le disent, en nommant la variable.
#[tokio::test]
async fn an_engine_the_binary_does_not_ship_is_refused_by_naming_its_variable() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = Session::serve(testing::server(workspace.path())?);
    open(&mut session, &workspace).await?;
    let said = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    let listed = session
        .call("speech_voices", json!({ "language": "sr" }))
        .await?;
    session.end().await?;

    let expected = (
        json!("no_synthesizer"),
        json!({
            "provider": "piper",
            "variable": "SVAROG_TTS",
            "accepted": ["elevenlabs", "google-tts"],
        }),
    );
    assert_eq!(code_and_details(&said)?, expected);
    assert_eq!(code_and_details(&listed)?, expected);
    Ok(())
}

/// Un `voix/` qui ne peut pas naître — un fichier porte déjà ce nom — est
/// refusé avant le moteur : rien n'est payé, ni au premier essai ni au
/// suivant.
#[tokio::test]
async fn a_voice_folder_that_cannot_be_made_is_refused_before_anything_is_paid() -> TestResult {
    let workspace = Workspace::new()?;
    fs::write(workspace.path().join("voix"), b"un fichier")?;
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let first = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    let again = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    session.end().await?;

    for result in [&first, &again] {
        let (code, details) = code_and_details(result)?;
        assert_eq!(code, json!("output_unwritable"), "{result}");
        assert_eq!(details, Value::Null);
    }
    assert_eq!(fake.synthesized(), 0, "le moteur a été payé");
    Ok(())
}

/// Une clé absente nomme la variable où elle manque. Que sa valeur ne sorte
/// pas, c'est le binaire qui le prouve, sur sa vraie fabrique
/// (`cmd/svarog-mcp/tests/speech.rs`).
#[tokio::test]
async fn a_missing_key_is_refused_by_naming_its_variable() -> TestResult {
    let workspace = Workspace::new()?;
    let missing = SynthesizerUnavailable::Adapter(SpeechError::MissingCredential {
        provider: Provider::ElevenLabs,
        variable: "ELEVENLABS_API_KEY",
    });
    let (engine, builds) = testing::refusing(Provider::ElevenLabs, missing);
    let mut session = session(&workspace, engine)?;
    open(&mut session, &workspace).await?;
    let result = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    let again = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    session.end().await?;

    let expected = (
        json!("missing_credential"),
        json!({ "provider": "eleven_labs", "variable": "ELEVENLABS_API_KEY" }),
    );
    assert_eq!(code_and_details(&result)?, expected);
    assert_eq!(code_and_details(&again)?, expected);
    assert_eq!(builds.load(Ordering::SeqCst), 1, "l'échec est retenu");
    Ok(())
}

/// Hors ligne, un moteur distant ne naît pas : les deux outils refusent
/// avant tout réseau, et nomment la variable à retirer.
#[tokio::test]
async fn offline_a_remote_engine_is_refused_by_both_tools() -> TestResult {
    let workspace = Workspace::new()?;
    let offline = SynthesizerUnavailable::Offline {
        provider: Provider::ElevenLabs,
        variable: "SVAROG_OFFLINE",
    };
    let (engine, _) = testing::refusing(Provider::ElevenLabs, offline);
    let mut session = session(&workspace, engine)?;
    open(&mut session, &workspace).await?;
    let said = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    let listed = session
        .call("speech_voices", json!({ "language": "sr" }))
        .await?;
    session.end().await?;

    let expected = (
        json!("offline"),
        json!({ "provider": "eleven_labs", "variable": "SVAROG_OFFLINE" }),
    );
    assert_eq!(code_and_details(&said)?, expected);
    assert_eq!(code_and_details(&listed)?, expected);
    Ok(())
}

/// Un `voix/` qui mène hors des racines est refusé avant que rien n'y soit
/// lu ou écrit, et avant que le moteur ne soit appelé.
#[tokio::test]
async fn a_voice_folder_leading_outside_the_roots_is_refused_before_anything() -> TestResult {
    let workspace = Workspace::new()?;
    let outside = workspace.outside("voix");
    fs::create_dir_all(&outside)?;
    let linked = link_to(&outside, &workspace.path().join("voix"));
    let fake = fake(&workspace)?;
    let mut session = opened(&workspace, &fake).await?;
    let result = synthesize(&mut session, "Dobar dan", SERBIAN, None).await?;
    session.end().await?;
    let left = files(&outside)?;
    fs::remove_dir_all(&outside)?;

    // L'oracle : le lien est bien posé, sans quoi le refus ne prouverait
    // rien.
    linked?;
    let (code, details) = code_and_details(&result)?;
    assert_eq!(code, json!("path_outside_roots"), "{result}");
    assert_eq!(details, Value::Null);
    assert_eq!(left, Vec::<String>::new(), "rien n'est écrit dehors");
    assert_eq!(fake.synthesized(), 0);
    let token = outside.to_string_lossy().replace('\\', "\\\\");
    assert!(!result.to_string().contains(&token), "{result}");
    Ok(())
}
