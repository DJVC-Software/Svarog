//! `speech_voices` : le catalogue du moteur, filtré par la langue, et ce
//! qu'il refuse.

use std::sync::atomic::Ordering;

use svarog_speech::{
    Error as SpeechError, LanguageTag, SynthOutput, SynthRequest, Synthesizer, Voice, VoiceId,
};

use super::*;

/// Ce que l'outil répond à `language`.
async fn voices(session: &mut Session, language: &str) -> Result<Value, Box<dyn StdError>> {
    session
        .call("speech_voices", json!({ "language": language }))
        .await
}

/// Une langue rend ses voix et celles qui la raffinent ; aucun projet n'est
/// demandé, rien n'est synthétisé.
#[tokio::test]
async fn the_catalog_answers_a_language_and_its_refinements() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let mut session = session(&workspace, testing::speaking(&fake).0)?;
    let serbian = success(&voices(&mut session, "sr").await?)?.clone();
    let french = success(&voices(&mut session, "fr-FR").await?)?.clone();
    let german = success(&voices(&mut session, "de").await?)?.clone();
    session.end().await?;

    assert_eq!(
        serbian,
        json!({
            "provider": "other",
            "voices": [
                { "id": "faux-sr", "name": "Glas", "language": "sr-Latn-RS", "gender": null },
            ],
        })
    );
    assert_eq!(french["voices"][0]["id"], json!("faux-fr"), "{french}");
    assert_eq!(german["voices"], json!([]), "{german}");
    assert_eq!(fake.listed(), 3);
    assert_eq!(fake.synthesized(), 0);
    Ok(())
}

/// Ce qui n'est pas une étiquette BCP 47 est refusé avant que le moteur ne
/// naisse.
#[tokio::test]
async fn a_language_that_is_not_a_tag_is_refused_before_the_engine() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (engine, builds) = testing::speaking(&fake);
    let mut session = session(&workspace, engine)?;
    let result = voices(&mut session, "serbe").await?;
    session.end().await?;

    assert_eq!(refusal(&result)?["code"], json!("invalid_language_tag"));
    assert_eq!(builds.load(Ordering::SeqCst), 0);
    Ok(())
}

/// Un moteur qui rend mille voix pour une langue.
struct Crowded;

impl Synthesizer for Crowded {
    fn voices(&self, lang: &LanguageTag) -> Result<Vec<Voice>, SpeechError> {
        let voices = (0..1_000).map(|rank| Voice {
            id: VoiceId::new(format!("voix-{rank:04}")),
            name: format!("Une voix au nom long, numéro {rank:04}, pour peser"),
            language: lang.clone(),
            gender: None,
            provider: svarog_speech::Provider::Other("foule".to_owned()),
        });
        Ok(voices.collect())
    }

    fn synthesize(&self, _req: SynthRequest) -> Result<SynthOutput, SpeechError> {
        Err(SpeechError::EmptyText)
    }
}

/// Un catalogue au-delà des 64 Kio d'une réponse est refusé, jamais
/// tronqué : une liste tronquée se lirait comme complète.
#[tokio::test]
async fn a_catalog_beyond_a_response_is_refused_never_truncated() -> TestResult {
    let workspace = Workspace::new()?;
    let crowded = Arc::new(Crowded);
    let mut session = session(&workspace, testing::speaking(&crowded).0)?;
    let result = voices(&mut session, "sr").await?;
    session.end().await?;

    let refused = refusal(&result)?;
    assert_eq!(refused["code"], json!("response_too_large"), "{refused}");
    assert_eq!(refused["details"]["maximum"], json!(65_536), "{refused}");
    let bytes = refused["details"]["bytes"].as_u64().ok_or("bytes absent")?;
    assert!(bytes > 65_536, "{refused}");
    Ok(())
}
