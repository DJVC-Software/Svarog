//! Les passes du master (SV-475) : ce qui se mesure avant le rendu pour
//! amener le mix à sa cible de sonie sous son plafond de crête.
//!
//! **Mesure.** Le mix de la timeline entière — quel que soit l'intervalle
//! demandé, pour que le gain d'une fenêtre soit celui de l'export — est
//! rendu seul, en flottant 32 bits (`mix.wav`) : un mix qui dépasse la
//! pleine échelle n'y est pas écrêté avant d'être mesuré. `ebur128` en lit
//! la sonie intégrée (`svarog_media`, SV-450), et le gain est l'écart à la
//! cible.
//!
//! **Essai**, quand il y a un plafond : ce mix passe par le gain et le
//! limiteur (`graph/master.rs`), s'encode comme la sortie l'encodera, et
//! se mesure encore. Deux écarts s'y lisent que la mesure seule ne voit
//! pas : ce que le limiteur retire de sonie en écrasant les crêtes, que le
//! gain rattrape, et ce que l'encodeur — l'AAC surtout — ajoute de crête
//! en reconstruisant le signal, dont le plafond du limiteur descend. Un seul essai ne
//! suffit pas toujours : l'épreuve trop faible de `tests/master.rs`, dont
//! les salves restent au plafond quel que soit le gain, finissait à −15,1
//! LUFS pour une cible de −14. Les essais se répètent donc jusqu'à tenir
//! la cible à 0,2 dB près, quatre au plus.
//!
//! Les passes ne lisent que du son, et tournent dans `start`, sur le fil
//! de la file : l'annulation s'entend entre deux passes.

use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::time::Duration;

use svarog_media::{FfmpegBinaries, FfmpegLoudnessMeter};
use svarog_platform::process::Command;
use svarog_timeline::MixLevels;

use crate::compile::{Assets, Mixing, Shot, compile_shot};
use crate::domain::{Error, GraphOutput, RenderFile, RenderJob, Streams};
use crate::effect_book::EffectBook;
use crate::fonts::FontIndex;
use crate::graph::{FilterGraph, FilterNode, Input, Labels, Stage};
use crate::port::Cancel;

use super::blocking::block_on;
use super::command::inputs;
use super::file_error;

/// Ce qu'une passe peut durer : celle d'un long épisode, avec de la marge.
const PATIENCE: Duration = Duration::from_hours(2);
/// La sonie d'un silence, plancher d'`ebur128`, en dixièmes : rien à
/// amener à la cible.
const SILENCE: i32 = -700;
/// Le plus grand gain que le master pose, en centièmes de dB.
const MOST: i32 = 4_000;
/// Le plus d'essais : un limiteur qui écrase des salves rend moins de
/// sonie qu'on ne lui donne de gain, et l'écart se referme en deux ou
/// trois.
const TRIALS: usize = 4;
/// L'écart à la cible qu'un essai laisse, en centièmes de dB.
const CLOSE: i32 = 20;
/// Ce que le plafond descend de plus que l'excès mesuré à l'essai, en
/// centièmes : l'encodeur ne rejoue pas l'essai à l'échantillon près.
const MARGIN: i32 = 10;

/// Ce que les passes lisent : la tâche, le poste, et le dossier du rendu.
pub(super) struct Bench<'a> {
    pub(super) job: &'a RenderJob,
    pub(super) fonts: &'a FontIndex,
    pub(super) effects: &'a EffectBook,
    pub(super) binaries: &'a FfmpegBinaries,
    pub(super) dir: &'a Path,
}

impl Bench<'_> {
    /// L'étage du master de la tâche ; `None` sans master, ou pour une
    /// tâche qui n'écrit pas de son.
    ///
    /// # Errors
    ///
    /// [`Error::Cancelled`] entre deux passes ; ce que la compilation
    /// refuse ; [`Error::Ffmpeg`] et [`Error::Spawn`] d'une passe ;
    /// [`Error::Follow`] pour une mesure illisible.
    pub(super) fn settle(&self, cancel: &dyn Cancel) -> Result<Option<Stage>, Error> {
        let master = self.job.timeline.master();
        if master.is_off() || self.job.streams == Streams::Picture {
            return Ok(None);
        }
        let mix = self.mix()?;
        let measured = self.measure(&mix)?.integrated;
        let mut stage = Stage {
            gain: master.lufs().map_or(0, |lufs| gain(lufs, measured)),
            ceiling: master.true_peak().map(|peak| peak * 10),
        };
        if stage.ceiling.is_some() {
            self.tune(&mix, &mut stage, cancel)?;
        }
        tracing::info!(?stage, measured, "master réglé");
        Ok(Some(stage))
    }

    /// `stage` réglé par des essais sur `mix`, jusqu'à ce que la sonie
    /// tienne la cible et la crête le plafond, au plus [`TRIALS`] fois.
    fn tune(&self, mix: &Path, stage: &mut Stage, cancel: &dyn Cancel) -> Result<(), Error> {
        let master = self.job.timeline.master();
        let ceiling = master.true_peak().map_or(0, |peak| peak * 10);
        for _ in 0..TRIALS {
            if cancel.is_cancelled() {
                return Err(Error::Cancelled);
            }
            let tried = self.measure(&self.trial(mix, *stage)?)?;
            let short = master.lufs().map_or(0, |lufs| gain(lufs, tried.integrated));
            let over = tried
                .true_peak()
                .map_or(0, |peak| (peak * 10 - ceiling).max(0));
            if short.abs() <= CLOSE && over == 0 {
                return Ok(());
            }
            stage.gain = (stage.gain + short).clamp(-MOST, MOST);
            if over > 0 {
                stage.ceiling = stage.ceiling.map(|limit| limit - over - MARGIN);
            }
        }
        Ok(())
    }

    /// Le mix de la timeline entière, rendu seul en flottant.
    fn mix(&self) -> Result<PathBuf, Error> {
        let assets = Assets {
            media: &self.job.media_index,
            fonts: self.fonts,
            effects: self.effects,
        };
        // Ce que le rendu tait ne compte pas : le master se mesure sur ce
        // qui reste (SV-484). Une piste guide non plus, même dans une
        // lecture (SV-485) : le gain entendu est celui de l'export.
        let shot = Shot {
            range: None,
            burn_in: None,
            mixing: Mixing::Without(&self.job.mixdown.silenced),
            audition: false,
        };
        let graph = compile_shot(&self.job.timeline, assets, shot)?.keeping(GraphOutput::Audio);
        let mix = self.dir.join("mix.wav");
        let mut args = start();
        args.extend(inputs(&graph));
        args.extend(self.filtered(&graph, "mix.txt")?);
        args.extend(["-c:a", "pcm_f32le", "-f", "wav"].map(OsString::from));
        args.push(mix.clone().into());
        self.run(args)?;
        Ok(mix)
    }

    /// `mix` sous `stage`, encodé comme la sortie l'encode.
    fn trial(&self, mix: &Path, stage: Stage) -> Result<PathBuf, Error> {
        let mut labels = Labels::default();
        let (video, audio) = (labels.video(), labels.audio());
        let mut graph = FilterGraph::new((video, audio));
        let source = graph.add_input(Input::File(mix.to_path_buf()));
        let read = FilterNode::new(
            "anull",
            [("", ""); 0],
            [source.audio(0).into()],
            [audio.into()],
        );
        graph.nodes.push(read);
        let graph = graph.mastered(stage);
        let trial = self.dir.join("trial.mka");
        let mut args = start();
        args.extend(inputs(&graph));
        args.extend(self.filtered(&graph, "trial.txt")?);
        let codec = self.job.output.preset.encoding().audio().args();
        args.extend(codec.into_iter().map(OsString::from));
        args.extend(["-f", "matroska"].map(OsString::from));
        args.push(trial.clone().into());
        self.run(args)?;
        Ok(trial)
    }

    /// La sonie de `file`, et la crête vraie de chacune de ses tranches.
    fn measure(&self, file: &Path) -> Result<MixLevels, Error> {
        let meter = FfmpegLoudnessMeter::new(self.binaries.ffmpeg().to_path_buf(), PATIENCE);
        meter.measure_mix(file).map_err(|error| {
            tracing::warn!(%error, file = %file.display(), "mesure du master");
            Error::Follow {
                kind: std::io::ErrorKind::InvalidData,
            }
        })
    }

    /// Le graphe d'une passe écrit dans le script `name` du dossier, comme
    /// celui du rendu (`prepare.rs`), et sa sortie audio.
    pub(super) fn filtered(&self, graph: &FilterGraph, name: &str) -> Result<Vec<OsString>, Error> {
        let script = self.dir.join(name);
        fs::write(&script, graph.to_string())
            .map_err(|error| file_error(RenderFile::FilterScript, &script, &error))?;
        Ok(vec![
            "-/filter_complex".into(),
            script.into(),
            "-map".into(),
            graph.outputs.1.to_string().into(),
        ])
    }

    /// Lance ffmpeg sur `args` et attend qu'il finisse.
    pub(super) fn run(&self, args: Vec<OsString>) -> Result<(), Error> {
        let command = Command::new(self.binaries.ffmpeg(), args, PATIENCE);
        tracing::debug!(command = %command, "passe du master");
        let output = block_on(command.run())?.map_err(|source| super::spawn_error(&source))?;
        if !output.status.success() {
            let stderr = String::from_utf8_lossy(&output.stderr);
            tracing::warn!(status = %output.status, %stderr, "passe du master en échec");
            return Err(Error::Ffmpeg {
                status: output.status,
            });
        }
        Ok(())
    }
}

/// Le gain, en centièmes de dB, qui amène `measured` à `target`, tous
/// deux en dixièmes ; nul pour un silence.
const fn gain(target: i32, measured: i32) -> i32 {
    if measured <= SILENCE {
        return 0;
    }
    let gain = (target - measured) * 10;
    if gain > MOST {
        MOST
    } else if gain < -MOST {
        -MOST
    } else {
        gain
    }
}

/// Les options d'une passe, avant ses entrées.
pub(super) fn start() -> Vec<OsString> {
    ["-hide_banner", "-nostdin", "-v", "error", "-nostats", "-y"]
        .map(OsString::from)
        .into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_gain_closes_the_gap_to_the_target_and_leaves_silence_alone() {
        assert_eq!(gain(-140, -82), -580);
        assert_eq!(gain(-140, -246), 1_060);
        assert_eq!(gain(-140, SILENCE), 0);
        assert_eq!(gain(-50, -690), MOST);
    }
}
