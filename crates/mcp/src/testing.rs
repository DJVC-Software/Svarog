//! Le harnais des tests du crate : un répertoire de travail à soi, un
//! serveur de production bâti dessus, et le journal du crate capturé
//! ([`Journal`]).
//!
//! Le service est celui du binaire, avec ses vrais adaptateurs ffmpeg :
//! aucun ne lance de processus tant qu'aucun média n'est importé. Les
//! tests du cycle de vie (SV-141) n'en importent aucun et ne demandent donc
//! ni ffmpeg ni les fixtures ; ceux des outils des médias (SV-142) sondent
//! et encodent pour de vrai, et rendent `Ok(())` sans rien affirmer sur un
//! poste sans ffmpeg (`tools/media/tests.rs`).
//!
//! Le moteur de rendu, lui, ne cherche jamais ffmpeg : [`server`] câble
//! celui d'un poste qui n'en a pas — le pendant exact des adaptateurs,
//! dont aucun n'est lancé. C'est ce qui fait de « aucun rendu » la réponse
//! d'un `render_status` sur un serveur neuf, et c'est ce qu'un test
//! exige. Les tests du rendu passent le leur par [`server_with`] ; celui
//! qui rend pour de vrai prend la file du poste, [`Machine`], et la passe
//! avec son moteur de synthèse par [`assemble`] (`testing/render.rs`).
//! Celui de l'aperçu qui compte les images rendues à la fois passe
//! [`Counted`], sans ffmpeg (`testing/preview.rs`).
//!
//! Le moteur de synthèse est, de même, celui d'un poste où rien n'est
//! posé : `SVAROG_TTS` vaut `piper` par défaut, et ce binaire ne le livre
//! pas. Les tests de la parole passent le leur par [`server_speaking`] —
//! le plus souvent un [`FakeSynthesizer`], qui écrit un vrai WAV et compte
//! ses appels (`testing/speech/fake.rs`) : aucune épreuve ne sort sur le réseau.
//!
//! **Les racines déclarées sont le répertoire du test et celui des
//! fixtures** — les médias de `just fixtures` vivent hors du répertoire de
//! travail, et sans leur racine tout `media_import` de la suite serait
//! refusé. Celle des fixtures n'est déclarée que si elle existe : sur un
//! poste où `just fixtures` n'a pas tourné, [`Roots::declare`] refuserait
//! une racine absente et *tous* les tests tomberaient, y compris ceux qui
//! ne touchent aucun média.

use std::error::Error as StdError;
use std::num::NonZeroUsize;
use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::time::Duration;

use serde_json::Value;
use svarog_media::{
    DiskCache, FfmpegAudioExtractor, FfmpegBeatTracker, FfmpegFrameSource, FfmpegLoudnessMeter,
    FfmpegProxyMaker, FfmpegSilenceDetector, FfmpegThumbnailer, FfmpegWaveformExtractor,
    FfprobeProber, ImportPolicy, MediaIndex, MediaService, Prober, ProxyPolicy, ServiceDeps,
    ThumbnailFormat,
};
use svarog_project::{PathGuard, ProjectDeps, ProjectService};

use crate::render::RenderEngine;
use crate::roots::Roots;
use crate::server::SvarogServer;
use crate::speech::SpeechEngine;

use self::render::NoFfmpeg;

mod journal;
mod preview;
mod project;
mod render;
mod session;
mod speech;
mod steady;
mod workspace;

pub(crate) use self::journal::Journal;
pub(crate) use self::preview::Counted;
pub(crate) use self::project::{CUT, with_a_bare_cut, written};
pub(crate) use self::render::{Machine, Ready};
pub(crate) use self::session::Session;
pub(crate) use self::speech::{
    FakeSynthesizer, Held, WAV_RATE, refusing, speaking, unshipped, write_wav,
};
pub(crate) use self::steady::Unsteady;
pub(crate) use self::workspace::{Workspace, cache_beside, synth_dir};

pub(crate) type TestResult = Result<(), Box<dyn StdError>>;

/// Ce que l'historique remonte : de quoi défaire tout ce qu'un test fait.
const HISTORY: usize = 100;

/// Un gibioctet : rien n'est évincé du cache pendant un test.
const CACHE_CAP: u64 = 1 << 30;

/// Aucun test ne l'attend : la première commande après une ouverture ou une
/// sauvegarde explicite écrit sans délai (SV-114).
const AUTOSAVE_INTERVAL: Duration = Duration::from_secs(5);

/// La version que le service annonce. Aucun défaut ne lui ressemble : le
/// fichier la porte parce qu'elle a été injectée.
const APP_VERSION: &str = "9.9.9-test";

/// Un délai qu'aucun test n'atteint : rien ne se lance.
const ADAPTER_TIMEOUT: Duration = Duration::from_secs(30);

/// `snake_case` ASCII : des mots en minuscules ou des chiffres, un seul
/// `_` entre deux mots, rien aux bords.
///
/// La forme que l'ADR 0007 impose à un code d'erreur ; les deux tables la
/// lisent ici, pour que « `snake_case` » veuille dire la même chose dans
/// les deux.
pub(crate) fn is_snake_case(code: &str) -> bool {
    let chars_allowed = code
        .bytes()
        .all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || byte == b'_');
    chars_allowed
        && !code.is_empty()
        && !code.starts_with('_')
        && !code.ends_with('_')
        && !code.contains("__")
}

/// Une page de `timeline_inspect` moins les quatre champs du rang
/// d'historique (SV-269) : la timeline seule.
///
/// Un retour en arrière rend la timeline d'avant l'écriture, non son
/// historique, qui a désormais de quoi refaire : c'est la timeline que les
/// épreuves d'un retour comparent à la page lue avant. Un champ du rang
/// absent est une erreur, pour qu'un nom mal écrit ici ne laisse pas
/// comparer la page entière.
///
/// # Errors
///
/// Une page qui n'est pas un objet, ou à qui un champ du rang manque.
pub(crate) fn timeline_of(mut page: Value) -> Result<Value, Box<dyn StdError>> {
    let fields = page.as_object_mut().ok_or("page qui n'est pas un objet")?;
    for field in [
        "history_position",
        "redo_position",
        "next_undo",
        "next_redo",
    ] {
        fields
            .remove(field)
            .ok_or_else(|| format!("{field} absent du résumé"))?;
    }
    Ok(page)
}

/// Le serveur de production, sur un service de projet neuf dont le cache
/// vit sous `root`, et un moteur de rendu qui ne cherche jamais ffmpeg.
///
/// # Errors
///
/// Celle du cache si `root` ne s'écrit pas, ou [`crate::SchemaError`].
pub(crate) fn server(root: &Path) -> Result<SvarogServer, Box<dyn StdError>> {
    server_with(root, Arc::new(NoFfmpeg))
}

/// Le même serveur, sur le moteur de rendu que le test pilote.
///
/// # Errors
///
/// Celles de [`server`].
pub(crate) fn server_with(
    root: &Path,
    renders: Arc<dyn RenderEngine>,
) -> Result<SvarogServer, Box<dyn StdError>> {
    assemble(root, renders, speech::unshipped())
}

/// Le même serveur, sur le moteur de synthèse que le test pilote.
///
/// # Errors
///
/// Celles de [`server`].
pub(crate) fn server_speaking(
    root: &Path,
    speech: SpeechEngine,
) -> Result<SvarogServer, Box<dyn StdError>> {
    assemble(root, Arc::new(NoFfmpeg), speech)
}

/// Le même serveur, sur les deux moteurs que le test pilote : le rendu et
/// la synthèse.
///
/// # Errors
///
/// Celles de [`server`].
pub(crate) fn assemble(
    root: &Path,
    renders: Arc<dyn RenderEngine>,
    speech: SpeechEngine,
) -> Result<SvarogServer, Box<dyn StdError>> {
    let roots = Arc::new(Roots::declare(&declared_roots(root))?);
    assembled(roots, root, renders, speech)
}

/// Le serveur de [`server`], dont les sorties vont aussi sous `scratch`,
/// comme celles du binaire sous le dossier provisoire du système (SV-491).
///
/// # Errors
///
/// Celles de [`server`].
pub(crate) fn server_scratched(
    root: &Path,
    scratch: &Path,
) -> Result<SvarogServer, Box<dyn StdError>> {
    let roots = Roots::declare(&declared_roots(root))?.with_scratch(scratch);
    assembled(
        Arc::new(roots),
        root,
        Arc::new(NoFfmpeg),
        speech::unshipped(),
    )
}

/// Le serveur sur `roots`, son cache sous `root`.
fn assembled(
    roots: Arc<Roots>,
    root: &Path,
    renders: Arc<dyn RenderEngine>,
    speech: SpeechEngine,
) -> Result<SvarogServer, Box<dyn StdError>> {
    let project = ProjectService::new(ProjectDeps {
        media: MediaService::new(media_deps(root)?),
        history: NonZeroUsize::new(HISTORY).ok_or("historique nul")?,
        autosave_interval: AUTOSAVE_INTERVAL,
        app_version: APP_VERSION.to_owned(),
        // Le même objet que celui que les outils consultent : c'est le
        // câblage du binaire, à l'identique (SV-164).
        bounds: Arc::clone(&roots) as Arc<dyn PathGuard>,
    });
    Ok(SvarogServer::new(project, renders, speech, roots)?)
}

/// Les racines d'un serveur d'épreuve : le répertoire du test, et celui des
/// fixtures quand il existe.
pub(crate) fn declared_roots(root: &Path) -> Vec<PathBuf> {
    let mut roots = vec![root.to_path_buf()];
    let fixtures = fixtures_dir();
    if fixtures.is_dir() {
        roots.push(fixtures);
    }
    roots
}

/// Le répertoire des médias de `just fixtures`.
///
/// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
/// `target/fixtures` à la racine du workspace.
pub(crate) fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// Les vrais adaptateurs ffmpeg — une seule sonde, partagée avec la source
/// de trames —, un cache sous `root`, un index vide. Aucun n'est lancé :
/// construire un adaptateur ne fait que retenir un chemin et un délai.
fn media_deps(root: &Path) -> Result<ServiceDeps, Box<dyn StdError>> {
    let prober: Arc<dyn Prober> = Arc::new(FfprobeProber::new(
        PathBuf::from("ffprobe"),
        ADAPTER_TIMEOUT,
    ));
    let ffmpeg = || PathBuf::from("ffmpeg");
    Ok(ServiceDeps {
        prober: Arc::clone(&prober),
        frames: Arc::new(FfmpegFrameSource::new(ffmpeg(), prober, ADAPTER_TIMEOUT)),
        proxies: Arc::new(FfmpegProxyMaker::new(
            ffmpeg(),
            ProxyPolicy::default(),
            ADAPTER_TIMEOUT,
        )),
        thumbnails: Arc::new(FfmpegThumbnailer::new(
            ffmpeg(),
            ThumbnailFormat::Png,
            ADAPTER_TIMEOUT,
        )),
        waveforms: Arc::new(FfmpegWaveformExtractor::new(ffmpeg(), ADAPTER_TIMEOUT)),
        loudness: Arc::new(FfmpegLoudnessMeter::new(ffmpeg(), ADAPTER_TIMEOUT)),
        beats: Arc::new(FfmpegBeatTracker::new(ffmpeg(), ADAPTER_TIMEOUT)),
        silences: Arc::new(FfmpegSilenceDetector::new(ffmpeg(), ADAPTER_TIMEOUT)),
        audio: Arc::new(FfmpegAudioExtractor::new(ffmpeg(), ADAPTER_TIMEOUT)),
        cache: DiskCache::new(cache_beside(root), CACHE_CAP)?,
        index: MediaIndex::default(),
        policy: ImportPolicy::default(),
    })
}
