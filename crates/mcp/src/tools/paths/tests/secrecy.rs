//! Ce qu'un refus laisse voir : un seul refus pour toutes les causes, et
//! aucun nom — ni celui d'une racine, ni celui du chemin reçu.

use super::*;

/// Un seul refus pour **toutes** les causes que la garde connaît.
///
/// Six causes, et les six comptent : deux d'entre elles ont leur propre
/// sortie dans le code — le lien qui sort, qui passe par la
/// canonicalisation, et le flux de données alternatif, qui sort avant
/// elle. Sans elles dans la liste, donner à l'une son propre message ne
/// ferait tomber aucun test, et le canal que le ticket demande de fermer
/// resterait ouvert sur ces branches-là. L'égalité porte sur le
/// `ToolError` entier : code, message et détails.
#[test]
fn every_refusal_is_the_same_whatever_the_cause() -> TestResult {
    let ground = Ground::new()?;
    let lien = ground.racine.join("ailleurs");
    link_to(&ground.dehors, &lien)?;
    let mut causes = vec![
        // Hors racine, et le fichier existe.
        ground.dehors.join("réel.txt"),
        // Hors racine, et rien n'existe sur ce volume.
        PathBuf::from("Z:").join("pas-de-volume").join("x.txt"),
        // La racine elle-même.
        ground.racine.clone(),
        // Sous un lien qui sort : la canonicalisation le voit.
        lien.join("réel.txt"),
    ];
    if cfg!(windows) {
        // Relative au lecteur : jamais rendue absolue.
        causes.push(PathBuf::from("C:x.txt"));
        // Flux de données alternatif : refusé avant la canonicalisation.
        causes.push(ground.racine.join("sortie.mp4:flux"));
    }
    let premier = ground.refusal(&causes[0])?;
    for cause in &causes {
        assert_eq!(ground.refusal(cause)?, premier, "{}", cause.display());
    }
    // Et la forme relative, que `Path` ne sait pas porter telle quelle.
    assert_eq!(ground.refusal_written("../../etc/passwd")?, premier);
    assert_eq!(ground.refusal_written("")?, premier);
    assert_eq!(premier.details, Some(json!({ "parameter": "path" })));
    Ok(())
}

/// Un refus ne nomme ni racine ni chemin — pas même celui que l'agent a
/// écrit, qui finirait au journal de son client.
///
/// Les deux jetons sont uniques à cet appel : sans eux, l'assertion serait
/// vraie par accident sur n'importe quelle phrase.
#[test]
fn a_refusal_names_neither_a_root_nor_the_path() -> TestResult {
    let workspace = Workspace::new()?;
    let jeton_racine = format!("sv164-racine-{}", std::process::id());
    let racine = workspace.path().join(&jeton_racine);
    fs::create_dir_all(&racine)?;
    let roots = Roots::declare(std::slice::from_ref(&racine))?;
    let jeton_chemin = format!("sv164-sortie-{}.mp4", std::process::id());
    let dehors = workspace.path().join(&jeton_chemin);
    let refused = checked(
        &ToolPath(dehors.to_string_lossy().into_owned()),
        &roots,
        "output",
    )
    .err()
    .ok_or("chemin hors racine accepté")?;
    let écrit = serde_json::to_string(&refused)?;
    assert!(!écrit.contains(&jeton_racine), "{écrit}");
    assert!(!écrit.contains(&jeton_chemin), "{écrit}");
    assert!(!écrit.contains("sv164"), "{écrit}");
    Ok(())
}

/// Le texte brut ne sort pas du module, `Debug` compris : les quatre
/// structures de paramètres dérivent `Debug`, et un `{:?}` sur l'une
/// d'elles recopierait sinon le chemin reçu dans un journal.
#[test]
fn the_debug_of_a_tool_path_does_not_carry_the_text() {
    let jeton = format!("sv164-debug-{}", std::process::id());
    let written = format!("C:/{jeton}/sortie.mp4");
    // L'oracle : le jeton est bien dans la valeur.
    assert!(written.contains(&jeton));
    let debug = format!("{:?}", ToolPath(written));
    assert!(!debug.contains(&jeton), "{debug}");
}
