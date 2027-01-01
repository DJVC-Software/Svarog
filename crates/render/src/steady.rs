//! L'analyse d'un média à stabiliser (SV-522) : la première passe de
//! libvidstab, `vidstabdetect`, qui lit tout le média et écrit les
//! mouvements de chaque trame dans un fichier que `vidstabtransform`
//! relit au rendu (`compile/steady.rs`).
//!
//! ```text
//! ffmpeg -hide_banner -nostdin -v error -nostats -progress pipe:2 -y -i <source>
//!        -filter_complex [0:v:0]vidstabdetect=shakiness=S:accuracy=15:result=<fichier>[v1]
//!        -map [v1] -f null -
//! ```
//!
//! **Ici, et pas dans `svarog-media`** : le chemin du fichier part dans
//! le texte d'un graphe de filtres, que ce crate sait échapper à ses deux
//! niveaux (`graph/escape.rs`) ; la progression se lit par le même
//! parseur que celle d'un rendu.
//!
//! **libvidstab n'est pas dans toutes les constructions de ffmpeg.**
//! [`FfmpegSteadier::detects`] le dit d'après le catalogue des filtres lu
//! au démarrage ; l'appelant refuse alors en clair plutôt que de lancer
//! un processus qui échouerait. `deshake`, le filtre d'une passe qu'on a
//! partout, n'en est pas le repli : sur la mire secouée de l'épreuve, il
//! laisse le repère bouger plus qu'avant (mesuré, ticket SV-522).
//!
//! **Lâcher le futur arrête l'analyse** : le processus est suivi, et son
//! arbre meurt avec lui (`platform::process`).

use std::io;
use std::path::PathBuf;

use svarog_media::FfmpegBinaries;
use svarog_platform::process::Command;
use svarog_timeline::Timecode;
use tokio::io::AsyncReadExt;

use crate::domain::{Error, Percent};
use crate::graph::{FilterGraph, FilterNode, Input, Labels};
use crate::progress::ProgressParser;

/// Ce que la première passe lit : au plus haut, la précision.
const ACCURACY: &str = "15";

/// Une analyse à mener : le média, sa durée pour la progression, la force
/// de l'analyse, et le fichier à écrire, dont le chemin est de l'UTF-8
/// (l'appelant le garantit, `compile/steady.rs` le relira en texte).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Detect {
    /// Le fichier du média, la source et jamais son proxy.
    pub source: PathBuf,
    /// Sa durée sondée.
    pub duration: Timecode,
    /// La force de l'analyse, de 1 à 10.
    pub shakiness: i32,
    /// Le fichier des mouvements, écrit par ffmpeg.
    pub output: PathBuf,
}

/// L'analyse par le ffmpeg du poste.
#[derive(Debug, Clone)]
pub struct FfmpegSteadier {
    ffmpeg: PathBuf,
    detects: bool,
}

impl FfmpegSteadier {
    /// L'analyse par les binaires que le démarrage a vérifiés.
    #[must_use]
    pub fn new(binaries: &FfmpegBinaries) -> Self {
        Self {
            ffmpeg: binaries.ffmpeg().to_path_buf(),
            detects: binaries.has_filter("vidstabdetect")
                && binaries.has_filter("vidstabtransform"),
        }
    }

    /// Ce ffmpeg a-t-il libvidstab, ses deux passes ?
    #[must_use]
    pub const fn detects(&self) -> bool {
        self.detects
    }

    /// Mène l'analyse `detect`, chaque avancée dite à `progress`.
    ///
    /// # Errors
    ///
    /// [`Error::Spawn`] si ffmpeg ne démarre pas ;
    /// [`Error::Follow`] si son flux se perd ; [`Error::Ffmpeg`] s'il
    /// échoue, ses dernières lignes au journal.
    pub async fn detect(&self, detect: &Detect, progress: impl Fn(Percent)) -> Result<(), Error> {
        let command = Command::new(&self.ffmpeg, arguments(detect), std::time::Duration::ZERO);
        // `start` ne rend que `Spawn` ; la ligne de commande est au journal.
        let mut child = command.start().map_err(|_| Error::Spawn {
            kind: io::ErrorKind::Other,
        })?;
        let mut stderr = child.take_stderr().ok_or(Error::Follow {
            kind: io::ErrorKind::BrokenPipe,
        })?;
        let mut parser = ProgressParser::new(Some(detect.duration));
        let mut buffer = vec![0u8; 8 * 1024];
        loop {
            let read = stderr
                .read(&mut buffer)
                .await
                .map_err(|error| Error::Follow { kind: error.kind() })?;
            if read == 0 {
                break;
            }
            for seen in parser.feed(&buffer[..read]) {
                seen.percent.into_iter().for_each(&progress);
            }
        }
        let status = child
            .wait()
            .await
            .map_err(|error| Error::Follow { kind: error.kind() })?;
        if status.success() {
            return Ok(());
        }
        tracing::warn!(%status, source = %detect.source.display(), "analyse de stabilisation en échec");
        Err(Error::Ffmpeg { status })
    }
}

/// La ligne de commande de `detect`, le graphe écrit par ce crate.
fn arguments(detect: &Detect) -> Vec<std::ffi::OsString> {
    let mut labels = Labels::default();
    let out = labels.video();
    let mut graph = FilterGraph::new((out, labels.audio()));
    let source = graph.add_input(Input::File(detect.source.clone()));
    let node = FilterNode::new(
        "vidstabdetect",
        [
            ("shakiness", detect.shakiness.to_string()),
            ("accuracy", ACCURACY.to_owned()),
            ("result", detect.output.to_string_lossy().into_owned()),
        ],
        [source.video(0).into()],
        [out.into()],
    );
    let head = [
        "-hide_banner",
        "-nostdin",
        "-v",
        "error",
        "-nostats",
        "-progress",
        "pipe:2",
        "-y",
        "-i",
    ];
    let mut args: Vec<std::ffi::OsString> = head.iter().map(Into::into).collect();
    args.push(detect.source.clone().into_os_string());
    args.extend(["-filter_complex".into(), node.to_string().into()]);
    args.extend(["-map".into(), out.to_string().into()]);
    args.extend(["-f", "null", "-"].map(Into::into));
    args
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_analysis_reads_the_first_video_stream_and_escapes_its_output() {
        let detect = Detect {
            source: PathBuf::from("/films/main.mp4"),
            duration: Timecode::ZERO,
            shakiness: 7,
            output: PathBuf::from("/cache/it's:here.trf"),
        };
        let args: Vec<String> = arguments(&detect)
            .into_iter()
            .map(|arg| arg.to_string_lossy().into_owned())
            .collect();
        let graph = args
            .iter()
            .skip_while(|arg| *arg != "-filter_complex")
            .nth(1)
            .cloned()
            .unwrap_or_default();
        assert_eq!(
            graph,
            r"[0:v:0]vidstabdetect=shakiness=7:accuracy=15:result=/cache/it\\\'s\\:here.trf[v1]"
        );
        assert!(args.windows(2).any(|pair| pair == ["-map", "[v1]"]));
    }
}
