//! Le service du projet, câblé : ce qu'il porte, et ce qu'il ne lance pas.
//!
//! Les outils du cycle de vie (SV-141) n'importent aucun média : les quatre
//! adaptateurs ffmpeg que le service des médias exige ne servent qu'à le
//! construire, et construire un adaptateur ne fait que retenir un chemin et
//! un délai. Un poste sans ffmpeg sert donc `project_new`, `project_open`,
//! `project_save`, `project_close`, `media_list` et le `timeline_inspect`
//! de SV-143, qui ne lit que la timeline ; c'est le premier import
//! (SV-142) qui dit que ffmpeg manque, dans le refus de l'outil.
//!
//! **ffmpeg n'est pas cherché au démarrage, et les vignettes restent en
//! PNG.** Le chercher, c'est [`FfmpegBinaries`](svarog_media::FfmpegBinaries) :
//! trois processus — `-version`, `-filters`, `-encoders` — devant
//! `initialize`, dont le budget est de 100 ms (docs/INGENIERIE.md § 4.2), et
//! un serveur qui ne démarrerait plus là où il démarre aujourd'hui. C'est ce
//! catalogue qui choisirait le WebP de
//! [`ThumbnailFormat::preferred`](svarog_media::ThumbnailFormat::preferred) ;
//! sans lui, le format est PNG, que tout ffmpeg encode. Une vignette de 320
//! colonnes y pèse une dizaine de kibioctets, sous les 32 Kio que
//! `media_info` plafonne — la même en WebP en pèse trois. Le jour où le
//! serveur cherchera ses binaires, le choix se fera là et `media_info`
//! servira du WebP sans changer d'une ligne : il annonce le format que le
//! port lui donne.
//!
//! Les réglages que personne ne donne encore — profondeur d'historique,
//! intervalle de sauvegarde automatique, plafond du cache — sont des
//! constantes nommées ici : chacune naîtra en configuration avec l'outil
//! qui la montre.

use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{
    DiskCache, Error, FfmpegAudioExtractor, FfmpegBeatTracker, FfmpegFrameSource,
    FfmpegLoudnessMeter, FfmpegProxyMaker, FfmpegSilenceDetector, FfmpegThumbnailer,
    FfmpegWaveformExtractor, FfprobeProber, ImportPolicy, MediaIndex, MediaService, Prober,
    ProxyPolicy, ServiceDeps, ThumbnailFormat,
};
use svarog_platform::paths::Paths;
use svarog_project::{PathGuard, ProjectDeps, ProjectService};

/// Ce que l'historique d'un projet remonte, en opérations : de quoi défaire
/// une session de montage entière (SV-154 l'expose).
const HISTORY: NonZeroUsize = match NonZeroUsize::new(100) {
    Some(depth) => depth,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Ce qui s'écoule entre deux sauvegardes automatiques (SV-114) : ce qu'un
/// arrêt brutal fait perdre au pire.
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(30);

/// Plafond du cache des proxys et des vignettes, sous `paths.cache`.
const CACHE_MAX_BYTES: u64 = 4 << 30;

/// Délai d'une sonde ou d'une extraction d'image : celles du service des
/// médias, et celles de l'aperçu (`render.rs`).
pub(crate) const PROBE_TIMEOUT: Duration = Duration::from_secs(30);

/// Délai d'une vignette, et celui d'un proxy, qui réencode une source
/// entière.
const THUMBNAIL_TIMEOUT: Duration = Duration::from_secs(60);
const PROXY_TIMEOUT: Duration = Duration::from_secs(120);
/// Délai d'une forme d'onde (SV-395) : elle décode tout le son de la plage,
/// comme un proxy réencode toute la source.
const WAVEFORM_TIMEOUT: Duration = Duration::from_secs(120);

/// Ce qu'est un proxy pour ce binaire : la politique qui l'**écrit**
/// (`media_deps`), et celle que l'aperçu **reconnaît** (`render.rs`,
/// SV-287).
///
/// Un seul endroit, et c'est le point : deux valeurs divergentes ne
/// casseraient rien — l'aperçu cesserait simplement de reconnaître les
/// proxys écrits et relirait les sources, deux fois plus lentement, sans
/// qu'aucune épreuve tombe.
pub(crate) fn proxy_policy() -> ProxyPolicy {
    ProxyPolicy::default()
}

/// Le service du projet : son index de médias, son historique, sa
/// sauvegarde automatique, et la version qu'il écrira dans le fichier.
///
/// `ffmpeg_dir` est le répertoire déclaré dans `[paths]` ; sans lui, les
/// deux binaires sont cherchés sur le `PATH` par leur nom. `bounds` est ce
/// que le chargement d'un projet a le droit d'ouvrir : les racines
/// déclarées au démarrage (SV-164), parce qu'un fichier `.svarog` nomme
/// les chemins de ses médias et que rien ne dit qu'ils sont à nous.
///
/// # Errors
///
/// [`Error`] si le répertoire de cache ne se crée pas ou si son index ne
/// s'y écrit pas.
pub fn service(
    paths: &Paths,
    ffmpeg_dir: Option<&Path>,
    bounds: Arc<dyn PathGuard>,
) -> Result<ProjectService, Error> {
    Ok(ProjectService::new(ProjectDeps {
        media: MediaService::new(media_deps(paths, ffmpeg_dir)?),
        history: HISTORY,
        autosave_interval: AUTOSAVE_INTERVAL,
        app_version: env!("CARGO_PKG_VERSION").to_owned(),
        bounds,
    }))
}

/// Les adaptateurs ffmpeg — une seule sonde, partagée avec la source de
/// trames, qui sonde avant chaque extraction —, le cache et un index vide.
fn media_deps(paths: &Paths, dir: Option<&Path>) -> Result<ServiceDeps, Error> {
    let prober: Arc<dyn Prober> =
        Arc::new(FfprobeProber::new(binary(dir, "ffprobe"), PROBE_TIMEOUT));
    let ffmpeg = || binary(dir, "ffmpeg");
    Ok(ServiceDeps {
        prober: Arc::clone(&prober),
        frames: Arc::new(FfmpegFrameSource::new(ffmpeg(), prober, PROBE_TIMEOUT)),
        proxies: Arc::new(FfmpegProxyMaker::new(
            ffmpeg(),
            proxy_policy(),
            PROXY_TIMEOUT,
        )),
        thumbnails: Arc::new(FfmpegThumbnailer::new(
            ffmpeg(),
            ThumbnailFormat::Png,
            THUMBNAIL_TIMEOUT,
        )),
        waveforms: Arc::new(FfmpegWaveformExtractor::new(ffmpeg(), WAVEFORM_TIMEOUT)),
        loudness: Arc::new(FfmpegLoudnessMeter::new(ffmpeg(), WAVEFORM_TIMEOUT)),
        beats: Arc::new(FfmpegBeatTracker::new(ffmpeg(), WAVEFORM_TIMEOUT)),
        silences: Arc::new(FfmpegSilenceDetector::new(ffmpeg(), WAVEFORM_TIMEOUT)),
        audio: Arc::new(FfmpegAudioExtractor::new(ffmpeg(), WAVEFORM_TIMEOUT)),
        cache: DiskCache::new(paths.cache.join("media"), CACHE_MAX_BYTES)?,
        index: MediaIndex::default(),
        policy: ImportPolicy::default(),
    })
}

/// Le binaire sous le répertoire déclaré, ou son nom seul, que l'OS
/// résoudra sur le `PATH`.
pub(crate) fn binary(dir: Option<&Path>, name: &str) -> PathBuf {
    dir.map_or_else(|| PathBuf::from(name), |dir| dir.join(name))
}
