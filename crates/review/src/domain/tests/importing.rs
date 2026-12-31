//! L'import des fichiers déposés (SV-350) : une écriture comme un geste,
//! partie une fois la scène montrée, une à la fois, et ce que sa réponse
//! laisse à dire de chaque fichier qui n'est pas entré.

use super::writing::{desk, gesture, later};
use super::*;

/// Deux fichiers déposés, le second hors des racines du serveur.
fn files() -> Vec<Dropped> {
    let file = |name: &str| Dropped {
        name: name.to_owned(),
        path: Ok(format!("C:\\montage\\{name}")),
    };
    vec![file("plan.mp4"), file("dehors.mp4")]
}

/// `dehors.mp4` refusé, tel que le serveur l'écrit.
fn refused() -> Said {
    let refusal = Refusal {
        code: "path_outside_roots".to_owned(),
        message: "path : hors des racines autorisées".to_owned(),
    };
    Said::Unimported(vec![Unimported {
        name: "dehors.mp4".to_owned(),
        said: Said::Refused(refusal),
    }])
}

/// Avant la scène, rien ne part. La scène montrée, les fichiers partent
/// en un seul import, que la fenêtre tient pour une écriture en vol :
/// aucun autre import ni geste ne part avant sa réponse. Sa réponse
/// remplace la scène, et dit le fichier refusé sous son nom.
///
/// La mutation qu'il tue, dans `domain/ask.rs` : l'import tenu pour la
/// description d'un média, que la fermeture de la fenêtre n'attend pas et
/// dont la réponse n'est pas celle d'une écriture.
#[test]
fn dropped_files_leave_in_one_import_held_as_a_write() -> TestResult {
    let mut early = reading()?;
    assert_eq!(early.import(&files()), None);
    let mut review = attached()?;
    assert_eq!(review.import(&files()), Some(Call::Import(files())));
    assert!(desk(&review)?.writing());
    assert_eq!(review.import(&files()), None);
    assert_eq!(review.propose(gesture()?), None);
    let wrote = Delivery::Wrote {
        said: Some(refused()),
        scene: later()?,
    };
    assert_eq!(review.deliver(wrote)?, None);
    let shown = desk(&review)?;
    assert_eq!(shown.scene(), &later()?);
    assert_eq!(shown.said(), Some(&refused()));
    assert!(!shown.busy());
    Ok(())
}
