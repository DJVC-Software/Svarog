//! Les chemins du fichier et la recherche des médias, par l'API publique :
//! un projet déplacé avec ses médias, un média renommé, un média déposé
//! dans un répertoire déclaré, un média introuvable. L'arithmétique des
//! chemins — relatif quand il y en a un, absolu sinon — est prouvée dans
//! `src/io/paths.rs`, où elle n'a pas besoin de disque.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::slice;

use svarog_media::{Error as MediaError, MediaInfo, Prober, Stream};
use svarog_project::{Anywhere, LoadReport, Project, ProjectMeta, load, save};
use svarog_timeline::{IdGen, MediaId, Timecode, fixtures};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le contenu d'un média de test : ce sont ses octets que l'empreinte
/// distingue, pas son nom.
const CONTENTS: &[u8] = b"les octets du media, ni un mp4 ni le voisin";

/// Un dossier vide pour ce test, dans le dossier temporaire du système.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-project-relink-{}-{name}",
        std::process::id()
    ));
    // Un test interrompu laisse son dossier : le vider plutôt que s'y
    // ajouter, sinon un média d'hier se ferait retrouver aujourd'hui.
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Décrit tout fichier par la même sonde : ces tests jugent des chemins et
/// des empreintes, pas ce qu'un conteneur porte.
struct FixedProber(MediaInfo);

impl Prober for FixedProber {
    fn probe(&self, _path: &Path) -> Result<MediaInfo, MediaError> {
        Ok(self.0.clone())
    }
}

/// Écrit `contents` en `source`, son répertoire créé au besoin.
fn media_file(source: &Path, contents: &[u8]) -> io::Result<()> {
    if let Some(parent) = source.parent() {
        fs::create_dir_all(parent)?;
    }
    fs::write(source, contents)
}

/// Un projet aux dates fixées dont l'index porte le fichier `source`,
/// sondé comme un son de dix secondes, et l'identifiant de ce média.
fn project_with(source: &Path) -> Result<(Project, MediaId), Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: "Relink".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    let sound = Stream::Audio {
        codec: "aac".to_owned(),
        sample_rate: 48_000,
        channels: 2,
        layout: Some("stereo".to_owned()),
        language: None,
    };
    let info = MediaInfo::new(
        source,
        "mov,mp4".to_owned(),
        Timecode::new(10, 1)?,
        vec![sound],
    )?;
    let mut project = Project::new(metadata, fixtures::simple_cut()?);
    let id = project
        .media
        .import(&FixedProber(info), &mut IdGen::new(), source)?;
    Ok((project, id))
}

/// Le chemin du média `id` dans le projet relu.
fn media_path(report: &LoadReport, id: MediaId) -> Result<PathBuf, Box<dyn StdError>> {
    Ok(report
        .project
        .media
        .entry(id)
        .ok_or("média absent de l'index relu")?
        .path
        .clone())
}

/// Le premier critère d'acceptation : le fichier dit où sont ses médias
/// par rapport à lui, donc le tout se déplace d'un bloc.
#[test]
fn a_project_moved_with_its_media_misses_nothing() -> TestResult {
    let origin = temp_dir("déplacé")?;
    let source = origin.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (project, id) = project_with(&source)?;
    let path = origin.join("projet.svarog");
    save(&project, &path)?;
    assert!(
        fs::read_to_string(&path)?.contains("\"media/clip.mp4\""),
        "le fichier porte le chemin relatif, avec `/` pour séparateur"
    );

    let elsewhere = temp_dir("déplacé-ailleurs")?;
    let moved = elsewhere.join("projet");
    fs::rename(&origin, &moved)?;
    let report = load(&moved.join("projet.svarog"), &[], &Anywhere)?;
    assert_eq!(report.missing, [], "rien ne manque");
    assert_eq!(
        media_path(&report, id)?,
        moved.join("media").join("clip.mp4"),
        "et le média est là où le projet est arrivé"
    );
    fs::remove_dir_all(elsewhere)?;
    Ok(())
}

/// Le second critère d'acceptation : le nom ne dit rien du contenu, et
/// c'est le contenu qui identifie un média.
#[test]
fn a_renamed_media_with_the_same_contents_is_found_by_its_fingerprint() -> TestResult {
    let dir = temp_dir("renommé")?;
    let source = dir.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (project, id) = project_with(&source)?;
    let path = dir.join("projet.svarog");
    save(&project, &path)?;

    let renamed = source.with_file_name("prise-2.mp4");
    fs::rename(&source, &renamed)?;
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(report.missing, []);
    assert_eq!(media_path(&report, id)?, renamed);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un fichier qui a pris le nom du média perdu n'est pas ce média : la
/// passe par nom vérifie le contenu avant d'accepter, et la passe par
/// empreinte trouve le vrai plus loin.
#[test]
fn a_file_that_took_the_name_but_not_the_contents_is_refused() -> TestResult {
    let dir = temp_dir("homonyme")?;
    let source = dir.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (project, id) = project_with(&source)?;
    let path = dir.join("projet.svarog");
    save(&project, &path)?;

    let renamed = source.with_file_name("prise-2.mp4");
    fs::rename(&source, &renamed)?;
    // Même nom, même poids, un octet de différence : sous le mébioctet,
    // les deux bouts que l'empreinte hache sont le fichier entier. Et
    // dans le répertoire du projet, fouillé avant son `media/`.
    let mut impostor = CONTENTS.to_vec();
    impostor[0] = b'L';
    media_file(&dir.join("clip.mp4"), &impostor)?;
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(report.missing, []);
    assert_eq!(
        media_path(&report, id)?,
        renamed,
        "le contenu tranche, pas le nom"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// « Par nom puis par empreinte » : quand deux fichiers portent le contenu
/// du média, celui qui porte aussi son nom gagne, même si l'autre vient
/// avant dans l'ordre du répertoire.
#[test]
fn a_copy_that_kept_the_media_name_is_preferred_to_one_that_did_not() -> TestResult {
    let dir = temp_dir("deux-copies")?;
    let source = dir.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (project, id) = project_with(&source)?;
    let path = dir.join("projet.svarog");
    save(&project, &path)?;

    fs::remove_file(&source)?;
    let named = dir.join("clip.mp4");
    media_file(&dir.join("aaa.mp4"), CONTENTS)?;
    media_file(&named, CONTENTS)?;
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(report.missing, []);
    assert_eq!(media_path(&report, id)?, named);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Les répertoires déclarés par l'appelant sont fouillés après ceux du
/// projet : un média rangé hors du projet s'y retrouve.
#[test]
fn a_media_left_in_a_declared_directory_is_found_there() -> TestResult {
    let dir = temp_dir("déclaré")?;
    let source = dir.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (project, id) = project_with(&source)?;
    let path = dir.join("projet.svarog");
    save(&project, &path)?;

    let declared = temp_dir("déclaré-ailleurs")?;
    let elsewhere = declared.join("clip.mp4");
    fs::rename(&source, &elsewhere)?;
    assert_eq!(
        load(&path, &[], &Anywhere)?.missing.len(),
        1,
        "hors des répertoires du projet, il manque"
    );
    let report = load(&path, slice::from_ref(&declared), &Anywhere)?;
    assert_eq!(report.missing, []);
    assert_eq!(media_path(&report, id)?, elsewhere);
    fs::remove_dir_all(dir)?;
    fs::remove_dir_all(declared)?;
    Ok(())
}

/// Un média qu'aucun répertoire candidat ne porte est rapporté, et le
/// projet s'ouvre quand même.
#[test]
fn a_media_found_nowhere_is_reported_with_its_last_path_and_the_dirs_searched() -> TestResult {
    let dir = temp_dir("manquant")?;
    let source = dir.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (project, id) = project_with(&source)?;
    let path = dir.join("projet.svarog");
    save(&project, &path)?;

    fs::remove_file(&source)?;
    let declared = temp_dir("manquant-ailleurs")?;
    let report = load(&path, slice::from_ref(&declared), &Anywhere)?;
    let missing = report.missing.first().ok_or("aucun manquant rapporté")?;
    assert_eq!(report.missing.len(), 1);
    assert_eq!(missing.id, id);
    assert_eq!(
        missing.last_path, source,
        "le chemin est résolu, pas relatif"
    );
    assert_eq!(
        missing.candidates,
        [dir.clone(), dir.join("media"), declared]
    );
    assert_eq!(
        media_path(&report, id)?,
        source,
        "l'index garde le dernier chemin connu"
    );
    assert!(report.violations.is_empty(), "{:?}", report.violations);
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le proxy d'un média est un chemin du fichier comme les autres (ADR
/// 0005) : écrit relatif, résolu à la relecture. Le cache peut l'avoir
/// évincé, donc son absence ne se rapporte pas.
#[test]
fn the_proxy_path_travels_with_the_project_too() -> TestResult {
    let origin = temp_dir("proxy")?;
    let source = origin.join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let (mut project, id) = project_with(&source)?;
    project
        .media
        .set_proxy(id, origin.join("cache").join("proxy.mp4"))?;
    let path = origin.join("projet.svarog");
    save(&project, &path)?;
    assert!(fs::read_to_string(&path)?.contains("\"cache/proxy.mp4\""));

    let elsewhere = temp_dir("proxy-ailleurs")?;
    let moved = elsewhere.join("projet");
    fs::rename(&origin, &moved)?;
    let report = load(&moved.join("projet.svarog"), &[], &Anywhere)?;
    let entry = report
        .project
        .media
        .entry(id)
        .ok_or("média absent de l'index relu")?;
    assert_eq!(
        entry.proxy.as_deref(),
        Some(moved.join("cache").join("proxy.mp4").as_path())
    );
    assert_eq!(report.missing, []);
    fs::remove_dir_all(elsewhere)?;
    Ok(())
}

/// Un projet rangé sous `projets/`, son média sous `projets/media/` et
/// son proxy dans un `proxies/` voisin : un chemin écrit sans `..`, un
/// autre avec. Rend l'identifiant du média et le chemin du fichier.
fn saved_beside_its_proxies(origin: &Path) -> Result<(MediaId, PathBuf), Box<dyn StdError>> {
    let source = origin.join("projets").join("media").join("clip.mp4");
    media_file(&source, CONTENTS)?;
    let proxy = origin.join("proxies").join("proxy.mp4");
    media_file(&proxy, CONTENTS)?;
    let (mut project, id) = project_with(&source)?;
    project.media.set_proxy(id, proxy)?;
    let path = origin.join("projets").join("projet.svarog");
    save(&project, &path)?;
    let text = fs::read_to_string(&path)?;
    assert!(text.contains("\"media/clip.mp4\""), "{text}");
    assert!(text.contains("\"../proxies/proxy.mp4\""), "{text}");
    Ok((id, path))
}

/// SV-499 : relire un projet puis le réécrire rend le même fichier,
/// octet pour octet — un chemin relatif qui remonte d'un cran ne revient
/// pas absolu, ce qui rendait le projet indéplaçable.
#[test]
fn a_relative_path_read_then_written_again_is_identical() -> TestResult {
    let origin = temp_dir("relu-reecrit")?;
    let (_, path) = saved_beside_its_proxies(&origin)?;
    let first = fs::read_to_string(&path)?;
    let report = load(&path, &[], &Anywhere)?;
    save(&report.project, &path)?;
    assert_eq!(fs::read_to_string(&path)?, first);
    fs::remove_dir_all(origin)?;
    Ok(())
}

/// SV-499 : un projet déplacé avec son dossier de proxys, puis réécrit
/// là-bas, garde ses chemins relatifs et se rouvre sans rien relier.
#[test]
fn a_project_moved_with_its_proxies_reopens_without_relinking() -> TestResult {
    let origin = temp_dir("proxys-deplaces")?;
    let (id, path) = saved_beside_its_proxies(&origin)?;
    let first = fs::read_to_string(&path)?;
    let elsewhere = temp_dir("proxys-deplaces-ailleurs")?;
    let moved = elsewhere.join("tout");
    fs::rename(&origin, &moved)?;
    let moved_file = moved.join("projets").join("projet.svarog");
    let report = load(&moved_file, &[], &Anywhere)?;
    save(&report.project, &moved_file)?;
    let reopened = load(&moved_file, &[], &Anywhere)?;
    assert_eq!(reopened.missing, []);
    let proxy = reopened
        .project
        .media
        .entry(id)
        .and_then(|entry| entry.proxy.clone())
        .ok_or("proxy absent de l'index relu")?;
    assert!(proxy.is_file(), "{}", proxy.display());
    assert_eq!(fs::read_to_string(&moved_file)?, first);
    fs::remove_dir_all(elsewhere)?;
    Ok(())
}
