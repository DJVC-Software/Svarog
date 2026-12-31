//! Ce qu'un fichier `.svarog` a le droit de **nommer**.
//!
//! Le chemin que l'agent écrit n'est pas le seul chemin qu'un appel
//! apporte : un fichier de projet nomme les chemins de ses médias, et
//! docs/INGENIERIE.md § 7 le range parmi les entrées externes à valider à
//! la frontière. Sans cette borne, un seul `project_open` sous une racine
//! — le cas nominal, « ouvre le projet que je viens de recevoir » —
//! suffisait à faire sonder, lire, décoder et muxer au serveur n'importe
//! quel fichier du disque, et à en rendre la vignette à l'agent.
//!
//! Les projets d'épreuve sont écrits par l'API du domaine avec une sonde
//! fixe : aucun ffmpeg, aucune fixture, et le chemin du média est celui
//! qu'on veut.

use svarog_media::{Error as MediaError, MediaInfo, Prober, Stream};
use svarog_project::{Project, ProjectMeta, save};
use svarog_timeline::{IdGen, Timecode, fixtures};

use super::*;

/// Décrit tout fichier de la même façon : ce test juge des chemins, pas ce
/// qu'un conteneur porte.
struct FixedProber(MediaInfo);

impl Prober for FixedProber {
    fn probe(&self, _path: &Path) -> Result<MediaInfo, MediaError> {
        Ok(self.0.clone())
    }
}

/// Écrit en `path` un projet dont l'index nomme `media`.
fn project_naming(path: &Path, media: &Path) -> Result<(), Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: "Reçu".to_owned(),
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
        media,
        "mov,mp4".to_owned(),
        Timecode::new(10, 1)?,
        vec![sound],
    )?;
    let mut project = Project::new(metadata, fixtures::simple_cut()?);
    project
        .media
        .import(&FixedProber(info), &mut IdGen::new(), media)?;
    save(&project, path)?;
    Ok(())
}

/// Le constat central : un `.svarog` posé sous une racine ne rend pas
/// autorisé ce qu'il nomme.
///
/// Le fichier visé **existe** et porte un contenu : sans cela le refus
/// pourrait venir de son absence. Et rien n'est ouvert après le refus —
/// c'est ce qui ferme la chaîne `media_list` → `media_info` →
/// `render_start`, dont chaque maillon lisait `entry.path` sans le juger.
#[tokio::test]
async fn opening_a_project_that_names_a_media_outside_the_roots_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let privé = workspace.outside("privé.mp4");
    fs::write(&privé, b"des octets qui ne regardent pas l'agent")?;
    // L'oracle : le média visé est bien là, et hors racine.
    assert!(privé.is_file(), "{}", privé.display());
    let projet = workspace.path().join("reçu.svarog");
    project_naming(&projet, &privé)?;

    let mut session = session(&workspace)?;
    let arguments = json!({ "path": projet.to_string_lossy() });
    assert_eq!(
        refused_code(&mut session, "project_open", arguments).await?,
        "media_outside_bounds"
    );
    // Aucun projet ouvert : aucun outil ne peut atteindre ce chemin.
    assert_eq!(
        refused_code(&mut session, "media_list", json!({})).await?,
        "no_project"
    );
    session.end().await?;
    let _ = fs::remove_file(&privé);
    Ok(())
}

/// Le refus ne dépend que du fichier, jamais du disque : deux projets
/// identiques à un chemin près — l'un vers un fichier hors racine qui
/// existe, l'autre vers un qui n'existe pas — reçoivent **la même**
/// réponse, à l'octet près.
///
/// C'est ce qui ferme l'oracle d'existence : avant, chaque entrée de
/// l'index passait par un `is_file()` dont le résultat ressortait dans
/// `missing`, si bien que `project_open` disait à l'agent si
/// `C:/…/secret.docx` était là.
#[tokio::test]
async fn a_media_outside_the_roots_is_refused_the_same_whether_it_exists() -> TestResult {
    let workspace = Workspace::new()?;
    let présent = workspace.outside("présent.mp4");
    let absent = workspace.outside("effacé.mp4");
    // Les deux projets sont écrits sur des fichiers qui existent —
    // l'empreinte de l'index les lit —, puis le second est effacé. Le
    // fichier `.svarog` ne garde que le chemin, et c'est tout ce qui
    // distingue les deux cas.
    let mut projets = Vec::new();
    for (rang, média) in [&présent, &absent].into_iter().enumerate() {
        fs::write(média, b"des octets")?;
        let projet = workspace.path().join(format!("reçu-{rang}.svarog"));
        project_naming(&projet, média)?;
        projets.push(projet);
    }
    fs::remove_file(&absent)?;
    // L'oracle : l'un est là, l'autre pas.
    assert!(présent.is_file() && !absent.exists());

    let mut réponses = Vec::new();
    for projet in &projets {
        let mut session = session(&workspace)?;
        let arguments = json!({ "path": projet.to_string_lossy() });
        réponses.push(session.call("project_open", arguments).await?);
        session.end().await?;
    }
    let [sur_présent, sur_absent] =
        <[Value; 2]>::try_from(réponses).map_err(|_| "deux réponses attendues")?;
    assert_eq!(sur_présent, sur_absent, "{sur_présent} / {sur_absent}");
    let _ = fs::remove_file(&présent);
    Ok(())
}

/// La borne tombe **avant** la retrouvaille des fichiers déplacés, et
/// c'est observable.
///
/// Le projet nomme un média hors racines qui n'est plus là, et un fichier
/// de même nom et de même contenu attend dans le répertoire du projet —
/// donc sous une racine. `relink::search` le retrouverait et l'entrée
/// prendrait ce chemin-là : une borne posée après lui accepterait
/// l'ouverture. C'est la mutation que ce test tue, et c'est aussi la
/// raison d'être de l'ordre — `relink` sonde `entry.path` (`is_file`)
/// avant de chercher, et ce chemin-là ne doit pas être touché.
///
/// Conséquence assumée : un projet dont un média a bougé ne se rattrape
/// pas si son ancien chemin est hors racines. Le remède est une racine de
/// plus au lancement, pas une sonde de plus au chargement.
#[tokio::test]
async fn the_bound_falls_before_the_search_for_moved_media() -> TestResult {
    let workspace = Workspace::new()?;
    let parti = workspace.outside("clip.mp4");
    fs::write(&parti, b"des octets")?;
    let projet = workspace.path().join("déplacé.svarog");
    project_naming(&projet, &parti)?;
    // Le média a bougé : son ancien chemin, hors racines, ne désigne plus
    // rien, et un fichier identique attend à côté du projet.
    fs::remove_file(&parti)?;
    fs::write(workspace.path().join("clip.mp4"), b"des octets")?;

    let mut session = session(&workspace)?;
    let arguments = json!({ "path": projet.to_string_lossy() });
    assert_eq!(
        refused_code(&mut session, "project_open", arguments).await?,
        "media_outside_bounds"
    );
    session.end().await?;
    Ok(())
}

/// Le contrôle positif : un média **sous** une racine s'ouvre, et le
/// rapport le dit manquant s'il n'est pas là. Sans lui, la borne pourrait
/// refuser tout projet portant un index et le test précédent resterait
/// vert.
#[tokio::test]
async fn a_project_whose_media_lives_under_a_root_still_opens() -> TestResult {
    let workspace = Workspace::new()?;
    let média = workspace.path().join("média").join("clip.mp4");
    fs::create_dir_all(média.parent().ok_or("le média n'a pas de répertoire")?)?;
    fs::write(&média, b"des octets")?;
    let projet = workspace.path().join("dedans.svarog");
    project_naming(&projet, &média)?;

    let mut session = session(&workspace)?;
    let arguments = json!({ "path": projet.to_string_lossy() });
    let ouvert = session.call("project_open", arguments).await?;
    let report = success(&ouvert)?;
    assert_eq!(report["missing_total"], json!(0), "{report}");
    session.end().await?;
    Ok(())
}
