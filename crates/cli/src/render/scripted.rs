//! Un moteur de rendu d'épreuve : aucun ffmpeg, aucun processus.
//!
//! Le patron est celui du serveur MCP (`mcp/src/tools/render/tests/`) :
//! [`Renderer`] est un trait public et [`Launch`] a quatre champs publics,
//! c'est la porte que le port a laissée ouverte. Le moteur pousse les
//! blocs qu'on lui a donnés, puis **reste dans son attente** jusqu'à ce
//! que le test le libère ou que l'annulation lui réponde `true`.
//!
//! Ce qu'il permet : éprouver l'annulation et le code de sortie qu'elle
//! vaut sur un poste nu, là où le rendu ffmpeg ne prouve que ce qu'un
//! poste équipé veut bien prouver.

use std::error::Error as StdError;
use std::num::NonZeroUsize;
use std::path::PathBuf;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::Duration;

use svarog_media::MediaIndex;
use svarog_render::{
    Error, Launch, OutputPreset, Progress, RenderHandle, RenderJob, RenderOutput, RenderQueue,
    RenderResult, Renderer,
};
use svarog_timeline::{Timecode, fixtures};

/// Entre deux sondages de l'annulation par le moteur d'épreuve.
const BEAT: Duration = Duration::from_millis(5);

/// Ce que le moteur d'épreuve a vu, et le levier du test.
#[derive(Default)]
pub(super) struct Script {
    /// `true` dès que l'annulation a répondu `true` au moteur : la demande
    /// d'arrêt reçue là où elle compte, et pas seulement émise.
    saw_cancel: AtomicBool,
    /// Le rendu a le droit d'aboutir.
    released: AtomicBool,
}

impl Script {
    /// Laisse le rendu arriver à son issue.
    pub(super) fn release(&self) {
        self.released.store(true, Ordering::SeqCst);
    }

    /// Si l'annulation a répondu `true` au moteur.
    pub(super) fn saw_cancel(&self) -> bool {
        self.saw_cancel.load(Ordering::SeqCst)
    }
}

/// Le moteur d'épreuve : il pousse ses blocs, puis attend.
struct ScriptedRenderer {
    script: Arc<Script>,
    blocks: Vec<Progress>,
    duration: Timecode,
}

impl Renderer for ScriptedRenderer {
    fn start(&self, launch: Launch) -> Result<RenderHandle, Error> {
        for block in &self.blocks {
            launch.sink.progress(*block);
        }
        let script = Arc::clone(&self.script);
        let cancel = launch.cancel;
        let path = launch.job.output.path.clone();
        let duration = self.duration;
        Ok(RenderHandle::new(move || {
            loop {
                if cancel.is_cancelled() {
                    script.saw_cancel.store(true, Ordering::SeqCst);
                    return Err(Error::Cancelled);
                }
                if script.released.load(Ordering::SeqCst) {
                    return Ok(RenderResult {
                        path,
                        duration,
                        elapsed: Duration::from_millis(1),
                    });
                }
                thread::sleep(BEAT);
            }
        }))
    }
}

/// Une file d'un fil sur le moteur d'épreuve de `script`.
pub(super) fn queue(
    script: &Arc<Script>,
    blocks: Vec<Progress>,
) -> Result<Arc<RenderQueue>, Box<dyn StdError>> {
    let renderer: Arc<dyn Renderer> = Arc::new(ScriptedRenderer {
        script: Arc::clone(script),
        blocks,
        duration: Timecode::new(5, 1)?,
    });
    Ok(Arc::new(RenderQueue::new(
        renderer,
        NonZeroUsize::new(1).ok_or("concurrence nulle")?,
    )?))
}

/// Une tâche que le moteur d'épreuve saura lancer : la timeline de
/// référence, aucun média — il n'en ouvre aucun.
pub(super) fn job(out: &str) -> Result<RenderJob, Box<dyn StdError>> {
    let output = RenderOutput {
        path: PathBuf::from(out),
        preset: OutputPreset::YouTube1080p,
        prefer_hardware: false,
        subtitles: None,
        fit: svarog_render::Fit::Exact,
    };
    Ok(RenderJob::new(
        Arc::new(fixtures::simple_cut()?),
        Arc::new(MediaIndex::default()),
        output,
        None,
    )?)
}
