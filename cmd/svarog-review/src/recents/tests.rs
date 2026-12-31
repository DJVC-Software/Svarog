use std::env;
use std::error::Error as StdError;

use serde_json::Value;

use super::*;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le répertoire `name`, neuf et vide.
fn empty(name: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = env::temp_dir().join(format!(
        "svarog-review-recents-{name}-{}",
        std::process::id()
    ));
    // Absent au premier passage : rien à retirer n'est pas un échec.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Le projet `name`, posé dans `dir` : seul son chemin compte.
fn project(dir: &Path, name: &str) -> Result<ProjectPath, Box<dyn StdError>> {
    let path = dir.join(format!("{name}.svarog"));
    fs::write(&path, "{}")?;
    Ok(ProjectPath::new(path)?)
}

/// Les chemins que le fichier des récents porte, dans l'ordre.
fn written(file: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let list: Vec<Value> = serde_json::from_slice(&fs::read(file)?)?;
    list.iter()
        .map(|entry| {
            let path = entry["path"].as_str().ok_or("chemin absent")?;
            Ok(path.to_owned())
        })
        .collect()
}

/// Les chemins des récents listés, et ceux qui manquent.
fn paths(listed: &[Recent]) -> (Vec<&str>, Vec<bool>) {
    let paths = listed.iter().map(|recent| recent.path.as_str()).collect();
    (paths, listed.iter().map(|recent| recent.missing).collect())
}

/// Un projet relancé remonte en tête, sans doublon ; le répertoire de
/// données, absent, est créé.
///
/// La mutation qu'il tue : un projet relancé ajouté une seconde fois.
#[test]
fn a_launched_project_comes_first_and_once() -> TestResult {
    let dir = empty("tete")?;
    let (a, b) = (project(&dir, "a")?, project(&dir, "b")?);
    let file = dir.join("donnees").join(FILE);
    let mut recents = Recents::read(file.clone());
    for path in [&a, &b, &a] {
        recents.record(path)?;
    }
    let kept = written(&file)?;
    fs::remove_dir_all(&dir)?;
    assert_eq!(kept, [a.as_str(), b.as_str()]);
    Ok(())
}

/// La liste relue dit manquant un projet effacé depuis, et tait un chemin
/// relatif et un fichier qui n'est pas un projet.
///
/// La mutation qu'il tue : un récent effacé dit présent, que l'accueil
/// ouvrirait.
#[test]
fn a_recent_whose_file_is_gone_is_listed_as_missing() -> TestResult {
    let dir = empty("disparu")?;
    let kept = project(&dir, "garde")?;
    let clip = dir.join("plan1.mp4");
    fs::write(&clip, "")?;
    let gone = dir.join("efface.svarog");
    let list = [
        kept.as_str(),
        gone.to_str().ok_or("chemin hors UTF-8")?,
        "relatif.svarog",
        clip.to_str().ok_or("chemin hors UTF-8")?,
    ];
    let file = dir.join(FILE);
    fs::write(&file, serde_json::to_vec(&list)?)?;
    let listed = Recents::read(file).listed();
    fs::remove_dir_all(&dir)?;
    let gone = gone.to_str().ok_or("chemin hors UTF-8")?;
    assert_eq!(
        paths(&listed),
        (vec![kept.as_str(), gone], vec![false, true])
    );
    Ok(())
}

/// Un récent hors d'atteinte au lancement — disque débranché, partage
/// hors ligne — se dit manquant, mais le fichier le garde quand un autre
/// projet est lancé : il reviendra avec son disque.
///
/// La mutation qu'il tue : la liste relue réduite à ce qui est là, qui
/// oublie le récent dès le premier projet lancé.
#[test]
fn a_recent_out_of_reach_is_kept_when_another_is_launched() -> TestResult {
    let dir = empty("hors-ligne")?;
    let away = ProjectPath::new(dir.join("debranche").join("Clip.svarog"))?;
    let kept = project(&dir, "garde")?;
    let file = dir.join(FILE);
    fs::write(&file, serde_json::to_vec(&[away.as_str(), kept.as_str()])?)?;
    let mut recents = Recents::read(file.clone());
    let missing = paths(&recents.listed()).1;
    let launched = project(&dir, "lance")?;
    recents.record(&launched)?;
    let rewritten = written(&file)?;
    fs::remove_dir_all(&dir)?;
    assert_eq!(rewritten, [launched.as_str(), away.as_str(), kept.as_str()]);
    assert_eq!(missing, [true, false]);
    Ok(())
}

/// La mutation qu'il tue : une liste sans borne, que chaque projet lancé
/// allonge.
#[test]
fn the_recents_keep_the_thirty_last_projects() -> TestResult {
    let dir = empty("trente")?;
    let file = dir.join(FILE);
    let mut recents = Recents::read(file.clone());
    let projects = (0..31)
        .map(|n| ProjectPath::new(dir.join(format!("p{n}.svarog"))))
        .collect::<Result<Vec<_>, _>>()?;
    for path in &projects {
        recents.record(path)?;
    }
    let kept = written(&file)?;
    fs::remove_dir_all(&dir)?;
    let expected: Vec<&str> = projects
        .iter()
        .rev()
        .take(30)
        .map(ProjectPath::as_str)
        .collect();
    assert_eq!(kept, expected);
    Ok(())
}

/// La liste d'avant SV-415, de chemins seuls, se relit sans date ; un
/// projet relancé y gagne la sienne.
///
/// La mutation qu'elle tue : l'ancien format oublié, et les récents de
/// chacun perdus à la mise à jour.
#[test]
fn the_former_list_of_paths_reads_and_a_launch_dates_it() -> TestResult {
    let dir = empty("ancien")?;
    let (a, b) = (project(&dir, "a")?, project(&dir, "b")?);
    let file = dir.join(FILE);
    fs::write(&file, serde_json::to_vec(&[a.as_str(), b.as_str()])?)?;
    let mut recents = Recents::read(file.clone());
    let before = recents.listed();
    let since = SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs();
    recents.record(&b)?;
    let after = Recents::read(file).listed();
    fs::remove_dir_all(&dir)?;
    assert_eq!(
        before
            .iter()
            .map(|recent| recent.opened)
            .collect::<Vec<_>>(),
        [None, None]
    );
    assert_eq!(paths(&after).0, [b.as_str(), a.as_str()]);
    assert!(after[0].opened.is_some_and(|opened| opened >= since));
    assert_eq!(after[1].opened, None);
    Ok(())
}

/// La mutation qu'il tue : un récent retiré sur l'accueil qui revient au
/// lancement suivant.
#[test]
fn a_forgotten_recent_leaves_the_file() -> TestResult {
    let dir = empty("retire")?;
    let (a, b) = (project(&dir, "a")?, project(&dir, "b")?);
    let file = dir.join(FILE);
    let mut recents = Recents::read(file.clone());
    recents.record(&a)?;
    recents.record(&b)?;
    recents.forget(&a)?;
    let kept = written(&file)?;
    fs::remove_dir_all(&dir)?;
    assert_eq!(kept, [b.as_str()]);
    Ok(())
}
