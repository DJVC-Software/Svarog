//! Le banc des épreuves de `svarog render` : le projet qu'on donne à
//! rendre au binaire, écrit dans un répertoire temporaire.
//!
//! Aucun média binaire dans le dépôt (docs/INGENIERIE.md § 3.5), donc
//! aucun projet tout fait non plus : le banc compose la timeline de
//! référence `fixtures::simple_cut` et, derrière ses deux identifiants de
//! médias, les fichiers de `just fixtures`, sondés comme un import les
//! sonderait.
//!
//! Le projet que le compilateur refuse ([`refused`]) n'a lui aucun média :
//! une timeline vide n'en nomme pas, et le refus arrive avant ffmpeg.

// Ce que le poste n'apporte pas se dit au lecteur du journal de test.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_project::{Project, ProjectMeta};
use svarog_timeline::{IdGen, MediaId, Timeline, fixtures};

/// Les deux médias des deux clips de `fixtures::simple_cut` : deux
/// contenus distincts, parce que l'index identifie par empreinte.
const PICTURES: [&str; 2] = ["testsrc-1080p-10s.mp4", "testsrc-2audio-5s.mp4"];

/// Délai de la sonde des médias de fixture.
const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Le projet à rendre, et le fichier que le rendu écrira.
pub struct Bench {
    dir: PathBuf,
    /// Le projet, écrit sur le disque.
    pub project: PathBuf,
    /// Ce que `--out` nomme ; il n'existe pas encore.
    pub out: PathBuf,
}

impl Drop for Bench {
    fn drop(&mut self) {
        // Le banc est un répertoire temporaire : ce qu'il reste après un
        // échec n'a plus de lecteur.
        let _ = fs::remove_dir_all(&self.dir);
    }
}

/// Les médias de `scripts/fixtures.sh`.
///
/// # Errors
///
/// Si les médias ne sont pas là : c'est une commande à lancer, pas un
/// poste sans ffmpeg — la distinction est celle de `probe.rs`.
fn fixtures_dir() -> Result<PathBuf, Box<dyn StdError>> {
    let dir = std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    );
    if !dir.join(PICTURES[0]).is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    Ok(dir)
}

/// Oracle indépendant de `media` : le système résout `ffmpeg` et
/// `ffprobe` sur le `PATH`, ou ne les trouve pas.
///
/// C'est l'oracle de `probe.rs`, et non [`binaries`] : sauter sur
/// `FfmpegBinaries::discover`, la fonction même que `engine::start`
/// appelle, ferait taire tous les bancs du rendu le jour où la détection
/// régresse — le vérificateur partagerait le bug.
#[must_use]
pub fn ffmpeg_installed() -> bool {
    ["ffmpeg", "ffprobe"].into_iter().all(|program| {
        process::Command::new(program)
            .arg("-version")
            .stdout(process::Stdio::null())
            .stderr(process::Stdio::null())
            .status()
            .is_ok()
    })
}

/// Les binaires du poste, cherchés comme la CLI les cherche.
///
/// # Errors
///
/// Ce que `media` a trouvé à redire, ou l'exécuteur qui n'a pas démarré.
pub fn binaries() -> Result<FfmpegBinaries, Box<dyn StdError>> {
    let config = svarog_platform::config::Config::default();
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    Ok(runtime.block_on(FfmpegBinaries::discover(&config))?)
}

/// Le générateur posé pour que son prochain identifiant soit `id`.
fn generator_at(id: MediaId) -> Result<IdGen, Box<dyn StdError>> {
    let next = serde_json::to_string(&id)?;
    Ok(serde_json::from_str(&format!(r#"{{"next":{next}}}"#))?)
}

/// L'index qui dit où sont les médias que `timeline` nomme.
fn index_for(
    binaries: &FfmpegBinaries,
    timeline: &Timeline,
) -> Result<MediaIndex, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), PROBE_TIMEOUT);
    let dir = fixtures_dir()?;
    let mut pictures = PICTURES.into_iter();
    let mut index = MediaIndex::default();
    for track in timeline.tracks() {
        for clip in track.clips().values() {
            let name = pictures
                .next()
                .ok_or("plus de média de test pour ce clip")?;
            let imported =
                index.import(&prober, &mut generator_at(clip.media)?, &dir.join(name))?;
            assert_eq!(
                imported, clip.media,
                "{name} n'a pas pris l'identifiant du clip"
            );
        }
    }
    Ok(index)
}

/// Les métadonnées d'un projet de test : rien qui pèse sur le rendu.
fn meta() -> ProjectMeta {
    ProjectMeta {
        name: "montage".to_owned(),
        created_at: 0,
        modified_at: 0,
        app_version: "0.0.0".to_owned(),
    }
}

/// Écrit `project` dans un répertoire à lui, que `name` distingue.
fn written(name: &str, project: &Project) -> Result<Bench, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-render-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let path = dir.join("montage.svarog");
    fs::write(&path, project.to_json()?)?;
    Ok(Bench {
        project: path,
        out: dir.join("final.mp4"),
        dir,
    })
}

/// Le projet de fixture : les deux clips de `simple_cut` et leurs médias.
fn bench(name: &str) -> Result<Bench, Box<dyn StdError>> {
    let mut project = Project::new(meta(), fixtures::simple_cut()?);
    project.media = index_for(&binaries()?, &project.timeline)?;
    written(name, &project)
}

/// Le banc, ou `None` si ce poste n'a pas de ffmpeg.
///
/// La coupure est l'absence de ffmpeg, et rien d'autre : tout le reste —
/// des fixtures absentes, un projet qui ne se sérialise plus, un import
/// qui ne rend plus l'identifiant attendu, un répertoire temporaire
/// refusé — remonte en erreur et fait tomber le banc. Un garde-fou qui
/// avale tout rendrait une régression indiscernable d'un poste nu.
///
/// # Errors
///
/// Ce que la composition ou l'écriture du projet empêchent, ffmpeg étant
/// là.
pub fn prepared(name: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        eprintln!("rendu non éprouvé : ffmpeg ou ffprobe absent du PATH");
        return Ok(None);
    }
    Ok(Some(bench(name)?))
}

/// Un projet que le compilateur refusera : une timeline vide, sans piste
/// ni clip, donc sans média à sonder — seuls les réglages sont repris de
/// la timeline de référence.
///
/// # Errors
///
/// Ce que le répertoire temporaire ou l'écriture du projet empêchent.
pub fn refused() -> Result<Bench, Box<dyn StdError>> {
    let settings = fixtures::simple_cut()?.settings();
    written("refused", &Project::new(meta(), Timeline::new(settings)))
}
