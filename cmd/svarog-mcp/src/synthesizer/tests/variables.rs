//! Ce qu'un refus fait poser est lu par la configuration : la variable
//! qu'il nomme, et les valeurs qu'il propose. L'oracle est `Config::load`,
//! puis la fabrique — jamais les constantes du câblage.

use super::*;

/// La variable qu'un refus nomme est celle que le chargeur de la
/// configuration lit : la poser, et elle seule, produit l'état refusé.
#[test]
fn the_variables_a_refusal_names_are_the_ones_the_configuration_reads() -> TestResult {
    let posed = env(&[("SVAROG_OFFLINE", "1"), ("SVAROG_TTS", "elevenlabs")]);
    let config = Config::load(&Sources {
        env: posed,
        file: None,
    })?;
    let refused = engine(&config, &paths()).synthesizer().err();
    let Some(SynthesizerUnavailable::Offline { variable, .. }) = refused else {
        return Err(format!("refus hors ligne attendu : {refused:?}").into());
    };
    let reread = Config::load(&Sources {
        env: env(&[(variable, "1")]),
        file: None,
    })?;
    assert!(reread.offline, "{variable} ne pose pas le mode hors ligne");

    let refused = engine(&Config::default(), &paths()).synthesizer().err();
    let Some(SynthesizerUnavailable::NotShipped { variable, .. }) = refused else {
        return Err(format!("refus de Piper attendu : {refused:?}").into());
    };
    let reread = Config::load(&Sources {
        env: env(&[(variable, "google-tts")]),
        file: None,
    })?;
    assert_eq!(reread.tts, SynthesizerKind::GoogleTts, "{variable}");
    Ok(())
}

/// Chaque valeur qu'un refus de moteur non livré propose se lit par la
/// configuration, et son moteur se construit. Une valeur écrite comme le
/// nom publié d'un moteur (`eleven_labs`) arrêterait le serveur au
/// démarrage ; une valeur d'un moteur non livré ferait tourner l'agent en
/// rond.
#[test]
fn the_values_a_refusal_proposes_are_read_by_the_configuration_and_built() -> TestResult {
    let refused = engine(&Config::default(), &paths()).synthesizer().err();
    let Some(SynthesizerUnavailable::NotShipped {
        variable, shipped, ..
    }) = refused
    else {
        return Err(format!("refus de Piper attendu : {refused:?}").into());
    };
    assert!(!shipped.is_empty(), "aucune valeur proposée");
    for &value in shipped {
        let config = Config::load(&Sources {
            env: env(&[(variable, value)]),
            file: None,
        })?;
        build_synthesizer(&wanted(&config, &paths()), &both_keys())?;
    }
    Ok(())
}
