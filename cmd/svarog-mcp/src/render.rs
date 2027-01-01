//! Le moteur de rendu, câblé : ce qu'il construit, et quand — la file de
//! rendu, et ce qui fait voir une trame (SV-149), ensemble.
//!
//! Le pendant de `project.rs`, et sa décision poussée d'un cran. Là-bas,
//! construire un adaptateur ne fait que retenir un chemin et un délai, si
//! bien que le service du projet naît au démarrage sans rien lancer. Ici,
//! construire la file lance le poste entier :
//! [`FfmpegBinaries::discover`] cherche les deux binaires et lance trois
//! processus, [`FfmpegRenderer::new`] sonde les encodeurs matériels —
//! jusqu'à cinq secondes par candidat — puis lit les polices installées.
//! Devant `initialize`, dont le budget est de 100 ms
//! (docs/INGENIERIE.md § 4.2), ce serait un serveur qui ne démarrerait
//! plus là où il démarre aujourd'hui, et sur un poste sans ffmpeg un
//! serveur qui ne démarrerait plus du tout — alors qu'il sert très bien le
//! cycle de vie, `media_list` et `timeline_inspect`.
//!
//! [`engine`] ne fait donc que retenir la configuration et une cellule
//! vide ; elle ne peut pas échouer, et `main.rs` n'y gagne aucune variante
//! d'erreur. La file naît au premier `render_start`, et c'est son refus
//! qui dit que ffmpeg manque — comme c'est le premier import qui le dit
//! pour les médias.
//!
//! `get_or_try_init` et non `get_or_init` : un échec ne fige pas la
//! cellule. Un poste qui gagne ffmpeg en cours de session rend au rappel
//! suivant, sans redémarrage, et deux rendus demandés en même temps se
//! sérialisent sur la sonde au lieu de la faire deux fois.
//!
//! La sonde elle-même se garde dans le cache, sous l'identité des binaires
//! (`poste.rs`, SV-417) : un serveur relancé sur le même ffmpeg ne
//! l'interroge plus.
//!
//! **L'aperçu sort de la même cellule.** La trame d'une timeline se compose
//! par le moteur même qui rend ([`FfmpegRenderer`], SV-082) : le premier
//! `preview` ou le premier `render_start` paie la sonde pour l'autre. La
//! trame d'un média et l'image qui encode l'une ou l'autre partent des
//! binaires que cette sonde a trouvés et vérifiés, et le format de l'image
//! est celui que leur catalogue d'encodeurs permet : WebP s'il y a
//! `libwebp`, PNG sinon.

use std::future::Future;
use std::num::NonZeroUsize;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use svarog_mcp::render::{EngineError, Preview, RenderEngine, Unavailable};
use svarog_media::{
    BinariesError, FfmpegBinaries, FfmpegFrameSource, FfprobeProber, ThumbnailFormat,
};
use svarog_platform::config::Config;
use svarog_render::{
    EffectBook, FfmpegFrameEncoder, FfmpegRenderer, FfmpegSteadier, RenderQueue, Renderer,
};

use crate::poste::Poste;
use crate::project::{PROBE_TIMEOUT, proxy_policy};
use tokio::runtime::Handle;
use tokio::sync::OnceCell;

/// Combien de rendus tournent à la fois.
///
/// Un seul : un rendu 1080p sature déjà les cœurs du poste, et deux
/// rendus concurrents se les disputent sans rien finir plus tôt. Comme
/// `HISTORY` et `AUTOSAVE_INTERVAL` de `project.rs`, ce réglage naîtra en
/// configuration avec l'outil qui le montre — `crates/platform` n'a
/// aujourd'hui aucune clé de rendu.
const RENDER_CONCURRENCY: NonZeroUsize = match NonZeroUsize::new(1) {
    Some(concurrency) => concurrency,
    // Évalué à la compilation : un zéro ici refuse le build.
    None => unreachable!(),
};

/// Ce qu'une image d'aperçu attend au plus de ffmpeg pour s'encoder :
/// le délai d'une extraction d'image, pour un travail du même ordre.
const IMAGE_TIMEOUT: Duration = PROBE_TIMEOUT;

/// Le moteur de rendu que le serveur porte : rien de construit, rien de
/// sondé, la configuration retenue pour le jour où un rendu ou un aperçu
/// sera demandé ; la sonde de ce jour-là gardée par `poste` (SV-417).
#[must_use]
pub fn engine(config: &Config, poste: Poste, effects: EffectBook) -> Arc<dyn RenderEngine> {
    Arc::new(FfmpegEngine {
        config: config.clone(),
        poste,
        effects,
        cell: OnceCell::new(),
    })
}

/// La file de rendu et l'aperçu sur le ffmpeg du poste, construits au
/// premier besoin.
struct FfmpegEngine {
    config: Config,
    poste: Poste,
    /// Les effets des extensions actives (SV-510), donnés au moteur.
    effects: EffectBook,
    cell: OnceCell<Built>,
}

/// Ce que la sonde du poste a bâti : la file, et l'aperçu sur le même
/// moteur.
struct Built {
    queue: Arc<RenderQueue>,
    preview: Preview,
}

impl RenderEngine for FfmpegEngine {
    fn queue(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<RenderQueue>, EngineError>> + Send + '_>> {
        Box::pin(async move {
            let built = self
                .cell
                .get_or_try_init(|| build(&self.config, &self.poste, &self.effects))
                .await?;
            Ok(Arc::clone(&built.queue))
        })
    }

    fn built(&self) -> Option<Arc<RenderQueue>> {
        self.cell.get().map(|built| Arc::clone(&built.queue))
    }

    fn preview(&self) -> Pin<Box<dyn Future<Output = Result<Preview, EngineError>> + Send + '_>> {
        Box::pin(async move {
            let built = self
                .cell
                .get_or_try_init(|| build(&self.config, &self.poste, &self.effects))
                .await?;
            Ok(built.preview.clone())
        })
    }
}

/// Chercher ffmpeg, sonder le poste, démarrer les fils de la file, et
/// poser l'aperçu sur le même moteur.
async fn build(config: &Config, poste: &Poste, effects: &EffectBook) -> Result<Built, EngineError> {
    let binaries = poste.binaries(config).await.map_err(|error| {
        // Frontière (docs/INGENIERIE.md § 2.4) : l'erreur entière se dit
        // une fois, au journal. Le message de `NotFound` énumère les
        // répertoires du poste, qui ne sortent pas dans une réponse.
        tracing::warn!(%error, "ffmpeg introuvable ou inutilisable : aucun rendu possible");
        EngineError::NoFfmpeg(unavailable(&error))
    })?;
    let height = proxy_policy().max_height;
    let poste = poste.clone();
    let sound = move |binaries: &FfmpegBinaries| poste.encoders(binaries);
    let renderer = FfmpegRenderer::sounding(binaries.clone(), Handle::current(), height, sound);
    let renderer = Arc::new(renderer.await.with_effects(effects.clone()));
    let queue = RenderQueue::new(
        Arc::clone(&renderer) as Arc<dyn Renderer>,
        RENDER_CONCURRENCY,
    )?;
    tracing::info!(
        concurrency = RENDER_CONCURRENCY.get(),
        "file de rendu prête"
    );
    Ok(Built {
        queue: Arc::new(queue),
        preview: preview(&binaries, renderer),
    })
}

/// L'aperçu : la trame d'une timeline par `renderer`, celle d'un média et
/// son image par les binaires que la sonde a vérifiés.
fn preview(binaries: &FfmpegBinaries, renderer: Arc<FfmpegRenderer>) -> Preview {
    let ffmpeg = binaries.ffmpeg().to_path_buf();
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), PROBE_TIMEOUT);
    Preview {
        timeline: renderer,
        media: Arc::new(FfmpegFrameSource::new(
            ffmpeg.clone(),
            prober,
            PROBE_TIMEOUT,
        )),
        encoder: Arc::new(FfmpegFrameEncoder::new(
            ffmpeg,
            ThumbnailFormat::preferred(binaries),
            IMAGE_TIMEOUT,
        )),
        steady: Arc::new(FfmpegSteadier::new(binaries)),
    }
}

/// La cause, telle que le port la nomme : un `match` sans joker, ici et
/// pas dans `crates/mcp`. Non que celui-ci ignore `svarog-media` — il en
/// tient déjà la table des codes —, mais parce que « où est ffmpeg » est
/// la question du câblage, qui porte la configuration ; l'adaptateur, lui,
/// ne connaît de la réponse que la valeur publiée.
const fn unavailable(error: &BinariesError) -> Unavailable {
    match error {
        BinariesError::NotFound { .. } => Unavailable::NotFound,
        BinariesError::TooOld { .. } => Unavailable::TooOld,
        BinariesError::MissingFilter { .. } => Unavailable::MissingFilter,
        BinariesError::Unparseable { .. } => Unavailable::Unparseable,
        BinariesError::Launch { .. } => Unavailable::Launch,
    }
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use svarog_media::{MIN_VERSION, Version};
    use svarog_platform::process;

    use super::*;

    /// Construire le moteur ne cherche rien : c'est toute la décision de
    /// ce fichier, et `built()` avant le premier rendu le dit.
    #[test]
    fn building_the_engine_probes_nothing_and_holds_no_queue() {
        let engine = engine(&Config::default(), Poste::new(None), EffectBook::new());
        assert!(engine.built().is_none());
    }

    /// Les cinq causes de la détection et la valeur que chacune doit
    /// recevoir. Écrites une à une : les cinq variantes se construisent
    /// toutes hors de `svarog-media`, `Version` et `process::Error` ayant
    /// leurs champs publics.
    fn named() -> [(BinariesError, Unavailable); 5] {
        [
            (
                BinariesError::NotFound {
                    searched: Vec::new(),
                },
                Unavailable::NotFound,
            ),
            (
                BinariesError::TooOld {
                    found: Version { major: 5, minor: 1 },
                    required: MIN_VERSION,
                },
                Unavailable::TooOld,
            ),
            (
                BinariesError::Launch {
                    source: process::Error::Timeout {
                        command: "ffmpeg -version".to_owned(),
                        timeout: Duration::from_secs(1),
                        pid: 4_242,
                    },
                },
                Unavailable::Launch,
            ),
            (
                BinariesError::MissingFilter {
                    name: "xfade".to_owned(),
                },
                Unavailable::MissingFilter,
            ),
            (
                BinariesError::Unparseable {
                    output: "git-2026".to_owned(),
                },
                Unavailable::Unparseable,
            ),
        ]
    }

    /// Chaque cause sous la sienne : un joker aurait rangé une cause
    /// nouvelle sous « introuvable », et deux bras intervertis feraient
    /// lire `launch` à qui n'a qu'un ffmpeg trop ancien — il réparerait
    /// une installation au lieu de la mettre à jour.
    #[test]
    fn every_detection_failure_keeps_its_own_cause() {
        for (error, cause) in named() {
            assert_eq!(unavailable(&error), cause, "{error}");
        }
    }
}
