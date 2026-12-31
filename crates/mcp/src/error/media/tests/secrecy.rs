//! Ce qu'un refus de ce domaine ne dit pas : le chemin du cache.
//!
//! L'ADR 0007 interdit « un chemin absolu hors racines » dans un
//! `message`, et SV-164 en fait la règle du ticket. Depuis que l'ouverture
//! borne l'index d'un projet, un seul chemin du domaine des médias est
//! encore hors racines par conception : l'entrée de cache que
//! `Error::Unwritable` nomme, dont `SVAROG_CACHE_DIR` fixe le répertoire.

use std::path::PathBuf;

use super::*;

/// Le refus d'une écriture de cache ne dicte pas à l'agent où ce cache
/// vit : le répertoire est celui du serveur, hors racines par conception
/// (`SVAROG_CACHE_DIR`), et l'ADR 0007 interdit un chemin absolu hors
/// racines dans un `message`.
///
/// Le jeton est unique à cet appel : sans lui, l'assertion serait vraie par
/// accident sur n'importe quelle phrase. Les deux formes comptent — le
/// refus nu, et le même enveloppé dans un `import`, où `details.source`
/// recopie le refus intérieur.
#[test]
fn a_refused_cache_write_never_names_the_cache_directory() -> TestResult {
    let jeton = format!("sv164-cache-{}", std::process::id());
    let cache = std::env::temp_dir().join(&jeton).join("vignette.png");
    let unwritable = || Error::Unwritable {
        path: cache.clone(),
        source: std::io::Error::from(std::io::ErrorKind::PermissionDenied),
    };
    // L'oracle : le message du domaine, lui, porte bien le jeton — sans
    // quoi ce test passerait quoi que fasse la table.
    assert!(unwritable().to_string().contains(&jeton));

    let enveloppé = Error::Import {
        path: PathBuf::from("clip.mp4"),
        source: Box::new(unwritable()),
    };
    for refusal in [ToolError::from(unwritable()), ToolError::from(enveloppé)] {
        let écrit = serde_json::to_string(&refusal)?;
        assert!(!écrit.contains(&jeton), "{écrit}");
    }
    Ok(())
}
