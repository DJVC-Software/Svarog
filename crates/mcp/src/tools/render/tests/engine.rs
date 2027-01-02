//! Le moteur d'épreuve : ce qu'il reçoit, ce qu'il pousse, et le levier du
//! test.
//!
//! Aucun ffmpeg, aucun processus : [`ScriptedRenderer`] *reçoit* un
//! [`Launch`] — ses quatre champs sont publics, c'est la porte que le port
//! a laissée ouverte —, **inscrit ce que la tâche demandait**, pousse les
//! blocs que le test lui a donnés, puis reste dans son attente jusqu'à ce
//! que le test le libère ou que l'annulation lui réponde `true`.
//!
//! L'inscription n'est pas décorative : sans elle, `launch.job` serait
//! jeté, et une `job()` qui rendrait une timeline vide, qui oublierait le
//! chemin de sortie ou qui replierait les trois presets sur un seul ne
//! ferait tomber aucun test. C'est pourtant la raison d'être de
//! `render_start`.
//!
//! Le puits est retenu lui aussi : la file ne garde que le dernier bloc
//! reçu d'un rendu qui tourne, si bien que lui en pousser un après coup
//! est le seul moyen de faire *varier* un avancement déjà lu.

use std::error::Error as StdError;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use svarog_render::{
    Error, Launch, Mixdown, OutputPreset, Percent, Progress, ProgressSink, RenderHandle,
    RenderResult, Renderer, Subtitles,
};
use svarog_timeline::{Ratio, Timecode, TransitionKind};

use super::{BEAT, ELAPSED_MILLIS};

/// Ce que le moteur d'épreuve rend une fois libéré.
#[derive(Clone)]
pub(super) enum Outcome {
    /// Le rendu a abouti, sur l'issue que le test a écrite.
    Done(RenderResult),
    /// Le moteur a nommé cette erreur.
    Failed(Error),
}

/// Ce qu'une tâche demandait, tel que le moteur l'a reçue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Received {
    /// Le fichier à écrire, entier : c'est le paramètre `output` de
    /// l'appel, et rien ne doit le réécrire.
    pub(super) output: PathBuf,
    /// La forme de sortie, telle que le preset publié la nomme.
    pub(super) preset: OutputPreset,
    /// Les noms des pistes de la timeline, dans l'ordre : l'instantané du
    /// projet ouvert, et non une timeline neuve.
    pub(super) tracks: Vec<String>,
    /// Les fondus que la timeline porte, dans l'ordre des pistes puis des
    /// coupes. Sans eux, un `set_transition` écrit par l'outil puis
    /// soumis au rendu ne se distinguerait pas d'un fondu jamais posé :
    /// les noms de pistes sont les mêmes des deux côtés.
    pub(super) fades: Vec<Fade>,
    /// Les sous-titres que la demande porte : le fichier attaché et son
    /// mode, ou `None`. Sans ce champ, un `subtitle_language` qui
    /// n'atteindrait jamais la tâche ne se distinguerait pas d'un rendu
    /// sans sous-titres — et c'est tout ce que ce paramètre fait.
    pub(super) subtitles: Option<Subtitles>,
    /// Ce que la tâche tait et ses pistes séparées (SV-484).
    pub(super) mixdown: Mixdown,
}

/// Un fondu tel que la tâche le porte : sa piste, sa coupe, sa forme et sa
/// durée.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct Fade {
    /// Nom de la piste qui le porte.
    pub(super) track: String,
    /// Instant de la coupe.
    pub(super) at: Timecode,
    /// Forme du fondu.
    pub(super) kind: TransitionKind,
    /// Durée du mélange.
    pub(super) duration: Timecode,
}

/// Une tâche reçue, et le puits par lequel on lui pousse des blocs.
struct Launched {
    received: Received,
    sink: Arc<dyn ProgressSink>,
}

/// Ce que le moteur d'épreuve a vu et fait, et le levier du test.
#[derive(Default)]
pub(super) struct Script {
    /// Combien de rendus ont été lancés. Un rendu annulé en attente
    /// n'atteint jamais le moteur, et ce compteur le prouve.
    started: AtomicUsize,
    /// `true` dès que l'annulation a répondu `true` au moteur : c'est la
    /// demande d'arrêt reçue là où elle compte, et pas seulement émise.
    saw_cancel: AtomicBool,
    /// Combien de rendus ont encore le droit de finir. Un compte et non un
    /// drapeau : libérer tout d'un coup ferait finir ensemble le rendu
    /// qu'on tient et celui qui attend derrière, et la transcription
    /// `queued` puis `running` puis `done` d'un même rendu ne serait plus
    /// observable.
    slots: AtomicUsize,
    /// Les tâches reçues, dans l'ordre des lancements.
    launched: Mutex<Vec<Launched>>,
}

impl Script {
    /// Laisse `count` rendus de plus arriver à leur issue.
    pub(super) fn release(&self, count: usize) {
        self.slots.fetch_add(count, Ordering::SeqCst);
    }

    /// Prend un droit de finir, s'il en reste un.
    fn take_slot(&self) -> bool {
        self.slots
            .fetch_update(Ordering::SeqCst, Ordering::SeqCst, |free| {
                (free > 0).then(|| free - 1)
            })
            .is_ok()
    }

    /// Combien de rendus ont atteint le moteur.
    pub(super) fn started(&self) -> usize {
        self.started.load(Ordering::SeqCst)
    }

    /// Si l'annulation a répondu `true` au moteur.
    pub(super) fn saw_cancel(&self) -> bool {
        self.saw_cancel.load(Ordering::SeqCst)
    }

    /// Ce que le moteur a reçu au lancement de rang `rank`.
    ///
    /// # Errors
    ///
    /// Si aucun lancement de ce rang n'a atteint le moteur : c'est un
    /// échec du test, pas une absence à interpréter.
    pub(super) fn received(&self, rank: usize) -> Result<Received, Box<dyn StdError>> {
        let launched = self.lock();
        launched
            .get(rank)
            .map(|entry| entry.received.clone())
            .ok_or_else(|| format!("rang {rank} : {} lancement(s) reçu(s)", launched.len()).into())
    }

    /// Pousse un bloc de plus vers le rendu de rang `rank`.
    ///
    /// # Errors
    ///
    /// Si aucun lancement de ce rang n'a atteint le moteur.
    pub(super) fn measure(&self, rank: usize, block: Progress) -> Result<(), Box<dyn StdError>> {
        let launched = self.lock();
        let entry = launched
            .get(rank)
            .ok_or_else(|| format!("rang {rank} : aucun lancement reçu"))?;
        entry.sink.progress(block);
        Ok(())
    }

    /// Le registre des lancements.
    ///
    /// Un verrou empoisonné se reprend : le panique qui l'a empoisonné a
    /// déjà fait échouer son test, et le masquer ici n'en cacherait aucun.
    fn lock(&self) -> MutexGuard<'_, Vec<Launched>> {
        self.launched.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Le moteur d'épreuve : il inscrit ce qu'il reçoit, pousse des blocs,
/// puis attend.
pub(super) struct ScriptedRenderer {
    script: Arc<Script>,
    blocks: Vec<Progress>,
    outcome: Outcome,
}

impl Renderer for ScriptedRenderer {
    fn start(&self, launch: Launch) -> Result<RenderHandle, Error> {
        self.script.started.fetch_add(1, Ordering::SeqCst);
        self.script.lock().push(Launched {
            received: received(&launch),
            sink: Arc::clone(&launch.sink),
        });
        for block in &self.blocks {
            launch.sink.progress(*block);
        }
        let script = Arc::clone(&self.script);
        let outcome = self.outcome.clone();
        let cancel = launch.cancel;
        Ok(RenderHandle::new(move || {
            loop {
                if cancel.is_cancelled() {
                    script.saw_cancel.store(true, Ordering::SeqCst);
                    return Err(Error::Cancelled);
                }
                if script.take_slot() {
                    return match &outcome {
                        Outcome::Done(result) => Ok(result.clone()),
                        Outcome::Failed(error) => Err(error.clone()),
                    };
                }
                std::thread::sleep(BEAT);
            }
        }))
    }
}

/// Ce que la tâche lancée demandait.
fn received(launch: &Launch) -> Received {
    let tracks = launch.job.timeline.tracks();
    Received {
        output: launch.job.output.path.clone(),
        preset: launch.job.output.preset.clone(),
        subtitles: launch.job.output.subtitles.clone(),
        mixdown: launch.job.mixdown.clone(),
        tracks: tracks.iter().map(|track| track.name.clone()).collect(),
        fades: tracks
            .iter()
            .flat_map(|track| {
                track.transitions().iter().map(|(&at, transition)| Fade {
                    track: track.name.clone(),
                    at,
                    kind: transition.kind.clone(),
                    duration: transition.duration,
                })
            })
            .collect(),
    }
}

/// Le moteur d'épreuve sur `script`.
pub(super) fn scripted(
    script: &Arc<Script>,
    blocks: Vec<Progress>,
    outcome: Outcome,
) -> ScriptedRenderer {
    ScriptedRenderer {
        script: Arc::clone(script),
        blocks,
        outcome,
    }
}

/// L'issue d'un rendu abouti, telle que les tests la relisent.
pub(super) fn finished() -> Result<RenderResult, Box<dyn StdError>> {
    Ok(RenderResult {
        path: PathBuf::from("rendus").join("sortie.mp4"),
        duration: Timecode::new(5, 1)?,
        elapsed: Duration::from_millis(ELAPSED_MILLIS),
    })
}

/// Un bloc de progression mesuré à `percent` pour cent.
pub(super) fn measured(percent: u8) -> Result<Progress, Box<dyn StdError>> {
    Ok(Progress {
        frame: 120,
        fps: Some(Ratio::new(2_497, 100)?),
        out_time: Timecode::new(24, 5)?,
        percent: Some(Percent::new(percent)?),
        speed: Some(Ratio::new(51, 50)?),
    })
}
