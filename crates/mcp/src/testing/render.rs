//! Les moteurs de rendu des épreuves : celui d'un poste sans ffmpeg, que
//! le serveur d'épreuve câble par défaut, celui dont la file est déjà
//! bâtie, que le test lui passe, et celui du poste, sur son vrai ffmpeg —
//! le seul des trois qui sache aussi faire voir une trame (SV-149).
//!
//! **Le moteur du poste, seul un test qui le demande l'obtient**
//! ([`Machine::detect`]) : le harnais de ce crate ne se met pas à exiger
//! ffmpeg pour les tests qui s'en passent. Il se bâtit comme le binaire
//! bâtit le sien au premier `render_start` (`cmd/svarog-mcp/src/render.rs`)
//! — la configuration lue de l'environnement, ffmpeg cherché et vérifié
//! par `media`, le rendu ffmpeg sondé, une file à un seul fil —, mais
//! d'avance, avant que le serveur ne serve : ce que l'épreuve mesure est
//! le rendu, pas sa construction paresseuse, que le binaire garde.

use std::error::Error as StdError;
use std::future::Future;
use std::num::NonZeroUsize;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{
    BinariesError, FfmpegBinaries, FfmpegFrameSource, FfprobeProber, ProxyPolicy, ThumbnailFormat,
};
use svarog_platform::config::{Config, Sources};
use svarog_render::{FfmpegFrameEncoder, FfmpegRenderer, FfmpegSteadier, RenderQueue};
use tokio::runtime::Handle;

use crate::render::{EngineError, Preview, RenderEngine, Unavailable};

/// Un rendu à la fois, comme le binaire.
const ONE: NonZeroUsize = NonZeroUsize::MIN;

/// Le délai d'une sonde, d'une trame ou d'une image : aucune épreuve ne
/// l'atteint.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Ce que rend `preview` d'un moteur d'épreuve.
type Looking<'a> = Pin<Box<dyn Future<Output = Result<Preview, EngineError>> + Send + 'a>>;

/// Le refus d'un moteur qui n'a pas d'aperçu : celui d'un poste sans
/// ffmpeg, la seule raison qu'un moteur réel aurait de n'en pas avoir.
fn without_preview() -> Looking<'static> {
    Box::pin(std::future::ready(Err(EngineError::NoFfmpeg(
        Unavailable::NotFound,
    ))))
}

/// Le moteur de rendu d'un poste sans ffmpeg : il refuse de construire sa
/// file, et n'en a jamais construit.
pub(crate) struct NoFfmpeg;

impl RenderEngine for NoFfmpeg {
    fn queue(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<RenderQueue>, EngineError>> + Send + '_>> {
        Box::pin(std::future::ready(Err(EngineError::NoFfmpeg(
            Unavailable::NotFound,
        ))))
    }

    fn built(&self) -> Option<Arc<RenderQueue>> {
        None
    }

    fn preview(&self) -> Looking<'_> {
        without_preview()
    }
}

/// Le moteur de rendu d'un serveur dont la file est déjà là : `built`
/// la rend, et `queue` n'a rien à construire.
///
/// Sa file est celle qu'un test a scriptée : aucun aperçu n'y est câblé,
/// et les épreuves qui la passent ne regardent rien.
pub(crate) struct Ready(pub(crate) Arc<RenderQueue>);

impl RenderEngine for Ready {
    fn queue(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<RenderQueue>, EngineError>> + Send + '_>> {
        Box::pin(std::future::ready(Ok(Arc::clone(&self.0))))
    }

    fn built(&self) -> Option<Arc<RenderQueue>> {
        Some(Arc::clone(&self.0))
    }

    fn preview(&self) -> Looking<'_> {
        without_preview()
    }
}

/// Le moteur du poste, déjà bâti : sa file et son aperçu.
struct Equipped {
    queue: Arc<RenderQueue>,
    preview: Preview,
}

impl RenderEngine for Equipped {
    fn queue(
        &self,
    ) -> Pin<Box<dyn Future<Output = Result<Arc<RenderQueue>, EngineError>> + Send + '_>> {
        Box::pin(std::future::ready(Ok(Arc::clone(&self.queue))))
    }

    fn built(&self) -> Option<Arc<RenderQueue>> {
        Some(Arc::clone(&self.queue))
    }

    fn preview(&self) -> Looking<'_> {
        Box::pin(std::future::ready(Ok(self.preview.clone())))
    }
}

/// Le ffmpeg du poste, et la file de rendu et l'aperçu bâtis dessus.
pub(crate) struct Machine {
    binaries: FfmpegBinaries,
    queue: Arc<RenderQueue>,
    preview: Preview,
}

impl Machine {
    /// Le poste, s'il sait rendre.
    ///
    /// `None` sans ffmpeg utilisable, comme `crates/render/tests/common` :
    /// absent, trop ancien, ou privé d'un filtre du rendu. Sous
    /// `SVAROG_REQUIRE_FFMPEG`, ce saut est une erreur. À appeler sur un
    /// exécuteur à plusieurs fils : le rendu y lance ses tâches pendant
    /// que le test attend.
    ///
    /// # Errors
    ///
    /// La configuration, un ffmpeg qui ne se laisse pas interroger, un
    /// fil de rendu refusé ; un poste nu sous `SVAROG_REQUIRE_FFMPEG`.
    pub(crate) async fn detect() -> Result<Option<Self>, Box<dyn StdError>> {
        let config = Config::load(&Sources {
            env: environment(),
            file: None,
        })?;
        let skipped = match FfmpegBinaries::discover(&config).await {
            Ok(binaries) => return Ok(Some(Self::build(binaries).await?)),
            Err(BinariesError::NotFound { .. }) => "ffmpeg absent".to_owned(),
            Err(BinariesError::TooOld { found, required }) => {
                format!("ffmpeg {found} sous {required}")
            }
            Err(BinariesError::MissingFilter { name }) => format!("filtre {name} absent de ffmpeg"),
            Err(other) => return Err(other.into()),
        };
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err(format!("{skipped}, et SVAROG_REQUIRE_FFMPEG est posée").into());
        }
        Ok(None)
    }

    /// La hauteur de proxy est celle de la politique que le harnais donne
    /// au service des médias (`testing.rs`) : l'aperçu (SV-287) ne
    /// reconnaît un proxy que sous la politique qui l'a écrit. Le moteur
    /// qui rend est celui qui compose la trame d'aperçu, comme dans le
    /// binaire (`cmd/svarog-mcp/src/render.rs`).
    async fn build(binaries: FfmpegBinaries) -> Result<Self, Box<dyn StdError>> {
        let height = ProxyPolicy::default().max_height;
        let renderer =
            Arc::new(FfmpegRenderer::new(binaries.clone(), Handle::current(), height).await);
        let queue = RenderQueue::new(Arc::clone(&renderer) as Arc<_>, ONE)?;
        let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), TIMEOUT);
        let ffmpeg = binaries.ffmpeg().to_path_buf();
        let preview = Preview {
            timeline: renderer,
            media: Arc::new(FfmpegFrameSource::new(ffmpeg.clone(), prober, TIMEOUT)),
            encoder: Arc::new(FfmpegFrameEncoder::new(
                ffmpeg,
                ThumbnailFormat::preferred(&binaries),
                TIMEOUT,
            )),
            steady: Arc::new(FfmpegSteadier::new(&binaries)),
        };
        Ok(Self {
            binaries,
            queue: Arc::new(queue),
            preview,
        })
    }

    /// Le `ffmpeg` que la file lance : celui qui relit ce qu'elle a rendu.
    pub(crate) fn ffmpeg(&self) -> &Path {
        self.binaries.ffmpeg()
    }

    /// Le moteur que le serveur d'épreuve reçoit : la file et l'aperçu du
    /// poste, déjà bâtis.
    pub(crate) fn engine(&self) -> Arc<dyn RenderEngine> {
        Arc::new(Equipped {
            queue: Arc::clone(&self.queue),
            preview: self.preview.clone(),
        })
    }
}

/// L'environnement du processus, lu comme `cmd/svarog-mcp/src/main.rs` le
/// lit : avec perte plutôt qu'en paniquant sur une valeur qui n'est pas de
/// l'Unicode.
fn environment() -> std::collections::BTreeMap<String, String> {
    std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}
