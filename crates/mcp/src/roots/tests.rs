//! Ce que déclarer une racine garantit, et ce qu'une racine mal déclarée
//! arrête.
//!
//! Tout ce qui se joue ici se joue sur la **forme** des chemins : une racine
//! brute comparée à un chemin canonicalisé rend un refus silencieux, que
//! dix tests d'évasion ne verraient pas — ils passeraient tous, pour la
//! mauvaise raison.

use std::fs;
use std::path::{Path, PathBuf};
use std::slice;

use super::*;
use crate::testing::{TestResult, Workspace};

/// La forme canonique d'un chemin qui existe : ce que `tools/paths.rs`
/// donnera à [`Roots::contains`].
fn resolved(path: &Path) -> Result<PathBuf, Box<dyn std::error::Error>> {
    Ok(fs::canonicalize(path)?)
}

/// Une racine se canonicalise à la déclaration, et une seule fois.
///
/// Deux écritures de la même racine — l'une avec un aller-retour
/// `sous/..`, l'autre en majuscules sur un système qui les ramène à la
/// casse du disque — bornent le même répertoire. Garder la racine telle
/// qu'elle a été écrite ferait échouer la comparaison de préfixe contre un
/// chemin canonicalisé : `Disk` n'est pas `VerbatimDisk`, et un composant
/// `Normal` se compare à l'octet près.
#[test]
fn a_root_is_canonicalised_once_at_declaration() -> TestResult {
    let workspace = Workspace::new()?;
    let racine = workspace.path().join("racine");
    fs::create_dir_all(racine.join("sous"))?;
    fs::write(racine.join("dedans.txt"), b"dedans")?;
    let cible = resolved(&racine.join("dedans.txt"))?;

    let detour = racine.join("sous").join("..");
    let roots = Roots::declare(&[detour])?;
    assert!(roots.contains(&cible), "{}", cible.display());

    #[cfg(windows)]
    {
        let criée = PathBuf::from(racine.to_string_lossy().to_uppercase());
        let roots = Roots::declare(&[criée])?;
        assert!(roots.contains(&cible), "{}", cible.display());
    }
    Ok(())
}

/// Une racine qui n'existe pas ne borne rien : le serveur ne démarre pas
/// plutôt que de servir une borne que l'opérateur croit posée.
#[test]
fn a_root_that_does_not_exist_refuses_to_start() -> TestResult {
    let workspace = Workspace::new()?;
    let absente = workspace.path().join("jamais-créée");
    let refused = Roots::declare(slice::from_ref(&absente));
    assert!(
        matches!(refused, Err(RootsError::Unresolvable { ref dir, .. }) if dir == &absente),
        "{refused:?}"
    );
    Ok(())
}

/// `fs::canonicalize` réussit sur un fichier : sans `is_dir`, une racine
/// pourrait être un fichier, sous lequel aucun chemin ne tombe jamais.
#[test]
fn a_root_that_is_a_file_refuses_to_start() -> TestResult {
    let workspace = Workspace::new()?;
    let fichier = workspace.path().join("racine.txt");
    fs::write(&fichier, "pas un répertoire")?;
    // L'oracle d'abord : le refus ne doit pas venir de la résolution.
    assert!(fs::canonicalize(&fichier).is_ok());
    let refused = Roots::declare(slice::from_ref(&fichier));
    assert!(
        matches!(refused, Err(RootsError::NotADirectory { ref dir }) if dir == &fichier),
        "{refused:?}"
    );
    Ok(())
}

/// Sans `--root`, c'est le répertoire courant qui borne le serveur — et
/// lui seul : une liste vide n'autorise pas tout.
#[test]
fn without_any_root_the_current_directory_bounds_the_server() -> TestResult {
    let roots = Roots::declare(&[])?;
    let courant = resolved(&std::env::current_dir()?)?;
    assert_eq!(roots.declared(), slice::from_ref(&courant));
    assert!(roots.contains(&courant.join("dedans.txt")));
    let dessus = courant
        .parent()
        .ok_or("le répertoire courant est une racine")?;
    assert!(!roots.contains(&dessus.join("dehors.txt")));
    Ok(())
}

/// Chaque racine déclarée borne : garder la dernière, ou la première,
/// fermerait un répertoire que l'opérateur a nommé.
#[test]
fn every_declared_root_is_crossable() -> TestResult {
    let workspace = Workspace::new()?;
    let une = workspace.path().join("une");
    let deux = workspace.path().join("deux");
    fs::create_dir_all(&une)?;
    fs::create_dir_all(&deux)?;
    fs::write(une.join("a.txt"), b"a")?;
    fs::write(deux.join("b.txt"), b"b")?;
    let roots = Roots::declare(&[une.clone(), deux.clone()])?;
    assert_eq!(roots.declared().len(), 2);
    assert!(roots.contains(&resolved(&une.join("a.txt"))?));
    assert!(roots.contains(&resolved(&deux.join("b.txt"))?));
    Ok(())
}

/// Le cache des médias vit **hors** des racines, par conception, et cela
/// se mesure sans ffmpeg.
///
/// L'autre témoin de cette règle (`tools/media/tests/importing.rs`) a
/// besoin d'un média réel et se saute en silence sur un poste sans
/// fixtures : là, il est vert sans rien observer. Celui-ci ne se saute
/// jamais, et il tombe le jour où le cache serait rangé sous la racine du
/// serveur d'épreuve.
#[test]
fn the_cache_falls_under_no_declared_root() -> TestResult {
    let workspace = Workspace::new()?;
    let roots = Roots::declare(&crate::testing::declared_roots(workspace.path()))?;
    let cache = crate::testing::cache_beside(workspace.path());
    // L'oracle : la racine du test est bien déclarée — sans quoi
    // l'assertion serait vraie pour la mauvaise raison.
    assert!(roots.contains(&resolved(workspace.path())?.join("dedans.txt")));
    assert!(!roots.admits(&cache), "{}", cache.display());
    assert!(
        !roots.admits(&cache.join("vignette.png")),
        "{}",
        cache.display()
    );
    Ok(())
}

/// La racine elle-même n'est pas un chemin de fichier : un projet créé
/// dessus écrirait son verrou et sa sauvegarde de secours à côté d'elle,
/// donc hors d'elle.
#[test]
fn a_root_contains_neither_itself_nor_its_siblings() -> TestResult {
    let workspace = Workspace::new()?;
    let racine = workspace.path().join("racine");
    fs::create_dir_all(&racine)?;
    let root = resolved(&racine)?;
    let roots = Roots::declare(&[racine])?;
    assert!(!roots.contains(&root));
    let mut voisin = root.clone().into_os_string();
    voisin.push(".lock");
    assert!(!roots.contains(Path::new(&voisin)));
    Ok(())
}

/// Un chemin rendu s'écrit depuis sa racine (ADR 0007) : sous deux racines
/// emboîtées, depuis la plus profonde, quel que soit l'ordre où elles ont
/// été déclarées ; hors de toute racine, il ne s'écrit pas.
#[test]
fn a_rendered_path_is_written_from_the_deepest_root_that_holds_it() -> TestResult {
    let workspace = Workspace::new()?;
    let haute = workspace.path().join("haute");
    let basse = haute.join("basse");
    fs::create_dir_all(basse.join("voix"))?;
    let fichier = basse.join("voix").join("phrase.wav");
    fs::write(&fichier, b"phrase")?;
    let attendu = Path::new("voix").join("phrase.wav");
    for declared in [
        [haute.clone(), basse.clone()],
        [basse.clone(), haute.clone()],
    ] {
        let roots = Roots::declare(&declared)?;
        assert_eq!(roots.relative(&fichier), Some(attendu.clone()));
    }
    let roots = Roots::declare(slice::from_ref(&basse))?;
    assert_eq!(roots.relative(&haute.join("dehors.wav")), None);
    assert_eq!(roots.relative(&basse), None, "la racine elle-même");
    Ok(())
}
