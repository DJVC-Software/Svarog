//! Le service de projet par l'API publique. Le banc est ici ; les tests
//! sont à côté : `cycle.rs` — le cycle de vie complet du critère
//! d'acceptation et les deux dates du fichier — et `wiring.rs` — la
//! sauvegarde automatique câblée aux commandes, le verrou pris et rendu,
//! et ce qu'un service sans projet ouvert refuse, reprise par la
//! sauvegarde automatique comprise —, `subtitles.rs`, les pistes
//! attachées, relues et rouvertes, et `revision.rs`, ce qui fait avancer
//! la révision du service et ce qui la laisse.
//!
//! Le service est bâti sur les vrais adaptateurs ffmpeg, qui ne lancent
//! rien tant qu'on n'importe pas : seuls les tests qui importent, dans
//! `cycle.rs` et `revision/attached.rs`, demandent un `ffmpeg` sur le poste
//! et les fixtures de `just fixtures` (docs/INGENIERIE.md § 3.5). Sans
//! ffmpeg, ils rendent `Ok(())` ; avec ffmpeg mais sans fixtures, ils
//! échouent en disant quoi lancer, comme celui du service des médias.
//!
//! Aucune horloge n'est simulée : les dates du fichier sont celles du
//! système (ADR 0005), et un test les encadre par ses propres lectures.

use std::error::Error as StdError;
use std::fs::{self, File};
use std::io;
use std::num::{NonZeroU32, NonZeroUsize};
use std::path::{Path, PathBuf};
use std::process;
use std::sync::Arc;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use svarog_media::{
    DiskCache, FfmpegAudioExtractor, FfmpegBeatTracker, FfmpegFrameSource, FfmpegLoudnessMeter,
    FfmpegProxyMaker, FfmpegSilenceDetector, FfmpegThumbnailer, FfmpegWaveformExtractor,
    FfprobeProber, ImportPolicy, MediaIndex, MediaService, Prober, ProxyPolicy, ProxyRule,
    ServiceDeps, ThumbnailFormat,
};
use svarog_project::{Anywhere, NewProject, ProjectDeps, ProjectService, ProjectSettings};
use svarog_timeline::{FrameRate, Timeline, TimelineSettings};

mod block;
mod cycle;
mod generated;
mod revision;
mod sequence;
mod subtitles;
mod wiring;

type TestResult = Result<(), Box<dyn StdError>>;

/// Un gibioctet : rien n'est évincé pendant un test.
const CACHE_CAP: u64 = 1 << 30;

/// Ce que l'historique remonte : de quoi défaire tout ce qu'un test fait.
const HISTORY: usize = 100;

/// La version du logiciel donnée au service. Aucun défaut ne lui
/// ressemble : le fichier la porte parce qu'elle a été injectée.
const APP_VERSION: &str = "9.9.9-test";

/// Ce qui doit s'écouler entre deux sauvegardes automatiques. Aucun test
/// ne l'attend : la première commande après une ouverture ou une
/// sauvegarde explicite écrit sans délai (SV-114).
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(5);

// Un dossier par test, dans le dossier temporaire du système : deux tests
// ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-project-service-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

// Oracle indépendant de l'adaptateur : le système résout `ffmpeg` sur le
// `PATH`, ou ne le trouve pas.
fn ffmpeg_installed() -> bool {
    process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

/// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
/// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// Le dossier d'un test qui importe : `None` sans ffmpeg — rien à sonder —,
/// une erreur qui dit quoi lancer si les fixtures manquent.
fn dir_with_ffmpeg(test: &str) -> Result<Option<PathBuf>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    if !fixtures_dir().join("testsrc-720p-noaudio-5s.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            fixtures_dir().display()
        )
        .into());
    }
    Ok(Some(temp_dir(test)?))
}

/// Un service dont le cache vit sous `root`, sans projet ouvert.
fn service(root: &Path) -> Result<ProjectService, Box<dyn StdError>> {
    service_with(media_deps(root)?)
}

/// Un service sur les adaptateurs de `media`, sans projet ouvert.
fn service_with(media: ServiceDeps) -> Result<ProjectService, Box<dyn StdError>> {
    Ok(ProjectService::new(ProjectDeps {
        media: MediaService::new(media),
        history: NonZeroUsize::new(HISTORY).ok_or("historique nul")?,
        autosave_interval: AUTOSAVE_INTERVAL,
        app_version: APP_VERSION.to_owned(),
        // Le harnais du domaine ne borne rien : les racines sont une
        // décision du serveur MCP (SV-164), pas du service.
        bounds: Arc::new(Anywhere),
    }))
}

/// Les vrais adaptateurs ffmpeg — une seule sonde, partagée avec la source
/// de trames —, un cache sous `root`, un index vide. La politique ne
/// demande ni proxy ni vignette pour la 720p des tests : l'import se
/// réduit à la sonde et à l'empreinte, ce que le service de projet
/// enchaîne, et les proxys sont prouvés là où ils sont produits.
fn media_deps(root: &Path) -> Result<ServiceDeps, Box<dyn StdError>> {
    let prober: Arc<dyn Prober> = Arc::new(FfprobeProber::new(
        PathBuf::from("ffprobe"),
        Duration::from_secs(30),
    ));
    let ffmpeg = || PathBuf::from("ffmpeg");
    Ok(ServiceDeps {
        prober: Arc::clone(&prober),
        frames: Arc::new(FfmpegFrameSource::new(
            ffmpeg(),
            prober,
            Duration::from_secs(30),
        )),
        proxies: Arc::new(FfmpegProxyMaker::new(
            ffmpeg(),
            ProxyPolicy::default(),
            Duration::from_secs(120),
        )),
        thumbnails: Arc::new(FfmpegThumbnailer::new(
            ffmpeg(),
            ThumbnailFormat::Png,
            Duration::from_secs(60),
        )),
        waveforms: Arc::new(FfmpegWaveformExtractor::new(
            ffmpeg(),
            Duration::from_secs(60),
        )),
        loudness: Arc::new(FfmpegLoudnessMeter::new(ffmpeg(), Duration::from_secs(60))),
        beats: Arc::new(FfmpegBeatTracker::new(ffmpeg(), Duration::from_secs(60))),
        silences: Arc::new(FfmpegSilenceDetector::new(
            ffmpeg(),
            Duration::from_secs(60),
        )),
        audio: Arc::new(FfmpegAudioExtractor::new(ffmpeg(), Duration::from_secs(60))),
        cache: DiskCache::new(root.join("cache"), CACHE_CAP)?,
        index: MediaIndex::default(),
        policy: ImportPolicy {
            proxy: ProxyRule::WhenLargerThan { height: 720 },
            thumbnails: false,
        },
    })
}

/// Un projet neuf nommé `name` : 1080p à 25 i/s sur une base de 48 kHz,
/// sans langue choisie.
fn new_project(name: &str) -> Result<NewProject, Box<dyn StdError>> {
    let time_base = NonZeroU32::new(48_000).ok_or("base de temps nulle")?;
    Ok(NewProject {
        name: name.to_owned(),
        timeline: TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?,
        settings: ProjectSettings::default(),
    })
}

/// Un SRT corrigé à la main : marque d'ordre d'octets, fins de ligne
/// Windows, blanc après le numéro, heures sur un chiffre, pas de ligne
/// vide finale.
///
/// Ce que `Transcript::from_srt` puis `to_srt` **ne** rendraient **pas** :
/// c'est là-dessus que « identique » veut dire « octet pour octet ».
///
/// Les répliques sont en **serbe cyrillique**, deux octets par lettre : le
/// cas fondateur du produit est « une vidéo française entre, une vidéo
/// serbe sort », et un corpus d'épreuve entièrement ASCII ne mesurerait pas
/// l'octet là où il compte.
const HAND_WRITTEN: &str = concat!(
    "\u{feff}1 \r\n0:00:01,500 --> 0:00:02,750\r\nПрва линија,\r\nдруга линија.\r\n",
    "\r\n\r\n2\r\n0:00:03,000 --> 0:00:04,000\r\nКрај."
);

/// Le `.srt` de `language` sous le répertoire frère du projet en `path`.
fn srt_path(path: &std::path::Path, language: &str) -> std::path::PathBuf {
    let mut sibling = path.as_os_str().to_os_string();
    sibling.push(".d");
    std::path::PathBuf::from(sibling)
        .join("subtitles")
        .join(format!("{language}.srt"))
}

/// La timeline telle qu'elle s'écrit : `Timeline` ne se compare pas — elle
/// porte le générateur d'identifiants —, et deux textes égaux disent deux
/// montages égaux, générateur compris.
fn shape(timeline: &Timeline) -> Result<String, Box<dyn StdError>> {
    Ok(serde_json::to_string(timeline)?)
}

/// Secondes depuis l'époque Unix, lues par le test : l'oracle de
/// l'horloge du service, lu ici et non demandé à lui.
fn unix_now() -> Result<u64, Box<dyn StdError>> {
    Ok(SystemTime::now().duration_since(UNIX_EPOCH)?.as_secs())
}

/// Pose la date de dernière écriture d'un fichier, en secondes Unix : la
/// granularité de l'horloge du système de fichiers est plus grossière que
/// l'écart entre deux écritures d'un test.
fn set_modified(path: &Path, seconds: u64) -> io::Result<()> {
    File::options()
        .write(true)
        .open(path)?
        .set_modified(SystemTime::UNIX_EPOCH + Duration::from_secs(seconds))
}
