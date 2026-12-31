//! Le dossier provisoire des sorties (SV-491) : il admet une écriture,
//! jamais une lecture, et rien qui en sorte.
//!
//! Le dossier provisoire est un répertoire du test, injecté par
//! [`Roots::with_scratch`] comme le binaire injecte `std::env::temp_dir()` :
//! le vrai dossier du poste est partagé, et un test qui y poserait un lien
//! le poserait pour tout le monde.

use super::*;

/// Le terrain : la racine de [`Ground`], et un dossier provisoire voisin
/// d'elle, hors d'elle.
struct Scratch {
    ground: Ground,
    dir: PathBuf,
    roots: Roots,
}

impl Scratch {
    fn new() -> Result<Self, Box<dyn std::error::Error>> {
        let ground = Ground::new()?;
        let dir = ground.dehors.join("..").join("provisoire");
        fs::create_dir_all(dir.join("claude-1000"))?;
        fs::write(dir.join("posé.mp4"), b"pose")?;
        let roots = Roots::declare(std::slice::from_ref(&ground.racine))?.with_scratch(&dir);
        Ok(Self { ground, dir, roots })
    }

    fn output(&self, path: &Path) -> Result<CheckedPath, ToolError> {
        output(&path_of(path), &self.roots, "output")
    }

    fn read(&self, path: &Path) -> Result<CheckedPath, ToolError> {
        checked(&path_of(path), &self.roots, "path")
    }
}

fn path_of(path: &Path) -> ToolPath {
    ToolPath(path.to_string_lossy().into_owned())
}

fn refused(verdict: Result<CheckedPath, ToolError>) -> Result<ToolError, String> {
    match verdict {
        Err(refusal) => Ok(refusal),
        Ok(accepted) => Err(format!("accepté : {}", accepted.as_path().display())),
    }
}

/// Une image d'essai dans un sous-dossier du dossier provisoire, qui
/// n'existe pas encore, s'écrit.
#[test]
fn an_output_in_the_scratch_dir_is_accepted() -> TestResult {
    let scratch = Scratch::new()?;
    let image = scratch
        .dir
        .join("claude-1000")
        .join("essai")
        .join("trame.png");
    let accepted = scratch.output(&image)?;
    assert_eq!(accepted.as_path(), image.as_path());
    Ok(())
}

/// Une sortie sous une racine reste admise par la porte des sorties.
#[test]
fn an_output_under_a_root_is_still_accepted() -> TestResult {
    let scratch = Scratch::new()?;
    scratch.output(&scratch.ground.racine.join("rendu.mp4"))?;
    Ok(())
}

/// Un `..` qui remonte du dossier provisoire vers un voisin est jugé sur
/// sa cible, qui n'est sous rien.
#[test]
fn an_output_leaving_the_scratch_dir_by_parent_traversal_is_refused() -> TestResult {
    let scratch = Scratch::new()?;
    let sortie = scratch.dir.join("..").join("dehors").join("trame.png");
    let refusal = refused(scratch.output(&sortie))?;
    assert_eq!(refusal.code, "path_outside_roots");
    Ok(())
}

/// Un lien posé dans le dossier provisoire vers un répertoire hors de
/// tout est suivi, et la sortie refusée.
#[test]
fn an_output_leaving_the_scratch_dir_by_a_link_is_refused() -> TestResult {
    let scratch = Scratch::new()?;
    let lien = scratch.dir.join("lien");
    link_to(&scratch.ground.dehors, &lien)?;
    let refusal = refused(scratch.output(&lien.join("trame.png")))?;
    assert_eq!(refusal.code, "path_outside_roots");
    Ok(())
}

/// Le dossier provisoire lui-même n'est pas un fichier de sortie.
#[test]
fn the_scratch_dir_itself_is_refused_as_an_output() -> TestResult {
    let scratch = Scratch::new()?;
    let refusal = refused(scratch.output(&scratch.dir))?;
    assert_eq!(refusal.code, "path_outside_roots");
    Ok(())
}

/// Un fichier du dossier provisoire hors racine ne se lit pas : ni import,
/// ni LUT, ni projet ne passent par la porte des sorties.
#[test]
fn a_read_in_the_scratch_dir_outside_the_roots_is_refused() -> TestResult {
    let scratch = Scratch::new()?;
    let posé = scratch.dir.join("posé.mp4");
    assert!(posé.is_file());
    let refusal = refused(scratch.read(&posé))?;
    assert_eq!(refusal.code, "path_outside_roots");
    assert!(!scratch.roots.admits(&posé));
    Ok(())
}

/// La racine du système de fichiers n'est jamais posée comme dossier
/// provisoire : `TMPDIR=/` ouvrirait l'écriture partout.
#[test]
fn a_filesystem_root_is_never_a_scratch_dir() -> TestResult {
    let ground = Ground::new()?;
    let top = ground
        .dehors
        .ancestors()
        .last()
        .ok_or("aucun ancêtre")?
        .to_path_buf();
    let roots = Roots::declare(std::slice::from_ref(&ground.racine))?.with_scratch(&top);
    assert_eq!(roots.scratch(), None);
    assert!(!roots.admits_output(&ground.dehors.join("trame.png")));
    Ok(())
}
