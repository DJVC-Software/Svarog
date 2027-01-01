//! Un aperçu d'épreuve, sans ffmpeg : ses trois ports rendent une trame
//! noire et son image, et comptent combien de trames se rendent à la fois
//! (SV-149, `tools/preview/tests.rs`).
//!
//! Chaque trame tient son fil le temps que le test lui donne, comme un
//! processus ffmpeg le tiendrait : deux appels qui se chevauchent se
//! chevauchent ici aussi, et le compte le dit.

use std::future::Future;
use std::path::Path;
use std::pin::Pin;
use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use bytes::Bytes;
use svarog_media::{Frame, FrameLayout, FrameSize, FrameSource, PixelFormat, ThumbnailFormat};
use svarog_render::{
    FrameEncoder, FramePreview, FrameRequest, Picture, Previewed, Read, RenderQueue,
};
use svarog_timeline::Timecode;

use crate::render::{EngineError, Preview, RenderEngine, Unavailable};
use crate::steady::Steadier;

/// Les trames d'une épreuve, et le compte de celles qui se rendent.
pub(crate) struct Counted {
    /// Ce que chaque trame tient son fil.
    hold: Duration,
    /// Combien se rendent en ce moment.
    rendering: AtomicUsize,
    /// Combien se sont rendues à la fois, au plus.
    most: AtomicUsize,
    /// Combien se sont rendues en tout.
    done: AtomicUsize,
}

impl Counted {
    /// Des trames qui tiennent chacune leur fil `hold`.
    pub(crate) fn new(hold: Duration) -> Arc<Self> {
        Arc::new(Self {
            hold,
            rendering: AtomicUsize::new(0),
            most: AtomicUsize::new(0),
            done: AtomicUsize::new(0),
        })
    }

    /// Le moteur qui les fait voir ; il n'a pas de file de rendu.
    pub(crate) fn engine(self: &Arc<Self>) -> Arc<dyn RenderEngine> {
        self.steadied(Arc::new(super::Unsteady))
    }

    /// Le même moteur, dont les analyses de stabilisation passent par
    /// `steady` (SV-522).
    pub(crate) fn steadied(self: &Arc<Self>, steady: Arc<dyn Steadier>) -> Arc<dyn RenderEngine> {
        Arc::new(Seeing(Preview {
            timeline: Arc::clone(self) as Arc<dyn FramePreview>,
            media: Arc::clone(self) as Arc<dyn FrameSource>,
            encoder: Arc::clone(self) as Arc<dyn FrameEncoder>,
            steady,
        }))
    }

    /// Combien de trames se sont rendues à la fois, au plus.
    pub(crate) fn most(&self) -> usize {
        self.most.load(Ordering::SeqCst)
    }

    /// Combien de trames se sont rendues en tout.
    pub(crate) fn done(&self) -> usize {
        self.done.load(Ordering::SeqCst)
    }

    /// Une trame noire de 16 × 9 à `at`, rendue en tenant le fil.
    fn rendered(&self, at: Timecode) -> Arc<Frame> {
        let now = self.rendering.fetch_add(1, Ordering::SeqCst) + 1;
        self.most.fetch_max(now, Ordering::SeqCst);
        std::thread::sleep(self.hold);
        self.rendering.fetch_sub(1, Ordering::SeqCst);
        self.done.fetch_add(1, Ordering::SeqCst);
        let layout = FrameLayout {
            width: 16,
            height: 9,
            format: PixelFormat::Rgba8,
        };
        // Les champs publics plutôt que `Frame::new` : la longueur est
        // celle de la disposition par construction, rien à refuser.
        Arc::new(Frame {
            width: layout.width,
            height: layout.height,
            format: layout.format,
            data: Bytes::from(vec![0; layout.byte_len()]),
            pts: at,
        })
    }
}

impl FramePreview for Counted {
    fn render_frame(&self, request: FrameRequest<'_>) -> Result<Previewed, svarog_render::Error> {
        Ok(Previewed {
            frame: self.rendered(request.at),
            read: Read::Source,
        })
    }
}

impl FrameSource for Counted {
    fn frame_at(
        &self,
        _: &Path,
        t: Timecode,
        _: FrameSize,
    ) -> Result<Arc<Frame>, svarog_media::Error> {
        Ok(self.rendered(t))
    }
}

impl FrameEncoder for Counted {
    fn encode(&self, _: &Frame, _: usize) -> Result<Picture, svarog_render::Error> {
        Ok(Picture {
            format: ThumbnailFormat::WebP,
            quality: Some(75),
            bytes: b"RIFF".to_vec(),
        })
    }
}

/// Le moteur d'un serveur qui ne fait que voir.
struct Seeing(Preview);

impl RenderEngine for Seeing {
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

    fn preview(&self) -> Pin<Box<dyn Future<Output = Result<Preview, EngineError>> + Send + '_>> {
        Box::pin(std::future::ready(Ok(self.0.clone())))
    }
}
