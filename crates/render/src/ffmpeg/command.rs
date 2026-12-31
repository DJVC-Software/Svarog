//! La ligne de commande d'un rendu : les options générales, les `-i` du
//! graphe, le script de filtres, les deux `-map`, les arguments
//! d'encodage de la sortie, et le fichier à écrire — dans cet ordre, le
//! seul que ffmpeg lise.
//!
//! ```text
//! ffmpeg -hide_banner -nostdin -v error -nostats -y -progress pipe:2
//!   -i a.mp4 -i b.mp4 -/filter_complex /tmp/…/filters.txt
//!   -map [v1] -map [a1] -c:v libx264 -crf 18 -pix_fmt yuv420p
//!   -c:a aac -b:a 192k -movflags +faststart -f mp4 final.mp4
//! ```
//!
//! `-progress pipe:2` : ffmpeg écrit ses blocs `clé=valeur` sur stderr,
//! que la tâche de suivi lit en continu (`follow.rs`). `-nostats` coupe
//! la ligne de statistiques qu'il y écrirait par ailleurs, `-v error` le
//! reste sauf les causes d'échec. `-y` écrase une sortie déjà là : le
//! refus nommé qu'annonce le port (`OutputExists`) appartient à SV-088,
//! et sans `-y` ffmpeg poserait une question que `-nostdin` empêche de
//! lire.
//!
//! Les arguments d'encodage sont ceux de l'encodeur matériel du poste
//! quand la sortie le préfère, ceux du preset sinon
//! ([`HardwareEncoders::args_for`]).
//!
//! Une tâche qui n'écrit que l'image ou que le son (SV-412) n'a qu'un
//! `-map`, suivi de `-an` ou de `-vn`.

use std::ffi::OsString;
use std::time::Duration;

use svarog_media::FfmpegBinaries;
use svarog_platform::process::Command;

use crate::domain::{Pace, RenderJob, Streams};
use crate::graph::{FilterGraph, Input};
use crate::hardware::HardwareEncoders;

use super::prepare::{Prepared, Work};

/// Ce que ffmpeg lit avant toute entrée.
const GLOBAL: [&str; 10] = [
    "-hide_banner",
    "-nostdin",
    "-v",
    "error",
    "-nostats",
    "-y",
    "-progress",
    "pipe:2",
    "-stats_period",
    // Un bloc toutes les deux dixièmes de seconde, et non la
    // demi-seconde par défaut : c'est la granularité de ce qu'un client
    // voit avancer, et le pas auquel l'annulation est entendue. Une
    // timeline de cinq secondes rendue trois fois plus vite que le temps
    // réel ne donnerait, à la demi-seconde, que deux ou trois blocs.
    "0.2",
];

/// La commande du rendu `prepared` de `job`, sur `binaries`.
pub(super) fn of(
    binaries: &FfmpegBinaries,
    prepared: &Prepared,
    job: &RenderJob,
    hardware: &HardwareEncoders,
) -> Command {
    let output = &job.output;
    let mut args: Vec<OsString> = GLOBAL.iter().map(OsString::from).collect();
    let Work { script, graph } = prepared.work();
    args.extend(inputs(graph));
    args.push("-/filter_complex".into());
    args.push(script.into());
    args.extend(maps(graph, job.streams));
    args.extend(paced(hardware.args_for(output), job.pace));
    args.push(output.path.clone().into());
    // Le délai de `platform::process` ne s'applique pas à un processus
    // suivi (`Command::start`) : un rendu dure ce qu'il dure, et c'est
    // l'annulation qui l'arrête.
    Command::new(binaries.ffmpeg(), args, Duration::ZERO)
}

/// Les arguments d'encodage `encoding`, à l'allure `pace` : un
/// brouillon presse x264 et x265, et laisse un encodeur matériel tel
/// quel, qui ne lit pas leurs réglages.
fn paced(mut encoding: Vec<OsString>, pace: Pace) -> Vec<OsString> {
    let software = encoding
        .iter()
        .any(|word| word == "libx264" || word == "libx265");
    if pace == Pace::Draft && software {
        encoding.extend(["-preset", "ultrafast"].map(OsString::from));
    }
    encoding
}

/// Les `-map` des sorties que `streams` écrit, et le refus explicite de
/// l'autre genre : sans `-an` ou `-vn`, ffmpeg n'ajouterait rien, mais
/// la ligne journalisée dirait mal ce que le fichier porte.
fn maps(graph: &FilterGraph, streams: Streams) -> Vec<OsString> {
    let (video, audio) = (graph.outputs.0.to_string(), graph.outputs.1.to_string());
    let words: Vec<String> = match streams {
        Streams::Picture => vec!["-map".into(), video, "-an".into()],
        Streams::Sound => vec!["-map".into(), audio, "-vn".into()],
        Streams::Both => {
            vec!["-map".into(), video, "-map".into(), audio]
        }
    };
    words.into_iter().map(OsString::from).collect()
}

/// Les entrées du graphe, dans l'ordre des `-i`.
///
/// Partagée avec l'aperçu d'une trame (`frame.rs`) : un graphe compilé
/// ouvre les mêmes fichiers, quelle que soit la sortie qu'on en tire.
pub(super) fn inputs(graph: &FilterGraph) -> Vec<OsString> {
    let mut args = Vec::with_capacity(graph.inputs.len() * 2);
    for input in &graph.inputs {
        match input {
            Input::File(path) => {
                args.push("-i".into());
                args.push(path.clone().into());
            }
            Input::Still(path) => {
                args.extend(["-loop", "1", "-i"].map(OsString::from));
                args.push(path.clone().into());
            }
            Input::Sequence { pattern, sequence } => {
                let rate = format!("{}/{}", sequence.rate.num(), sequence.rate.den());
                let first = sequence.first.to_string();
                let options = ["-framerate", &rate, "-start_number", &first, "-i"];
                args.extend(options.map(OsString::from));
                args.push(pattern.clone().into());
            }
            Input::Lavfi(description) => {
                args.extend(["-f", "lavfi", "-i"].map(OsString::from));
                args.push(description.into());
            }
        }
    }
    args
}

#[cfg(test)]
mod tests {
    use std::path::PathBuf;

    use std::ffi::OsString;

    use super::{Input, Pace, inputs, paced};
    use crate::graph::{FilterGraph, Labels};

    /// Les chemins que le ticket nomme, et ceux qu'un interpréteur de
    /// commandes lirait : point-virgule, substitution, apostrophe,
    /// espaces, cyrillique, accent grave, tube, esperluette, et les deux
    /// formes de variable de `cmd.exe`.
    ///
    /// Écrits à la main, jamais engendrés : ce sont eux que l'épreuve
    /// compare, et les dériver reviendrait à comparer une valeur à
    /// elle-même.
    const HOSTILE: [&str; 6] = [
        r"C:\a;rm -rf b\clip.mp4",
        r"C:\a$(id)`whoami`\clip.mp4",
        r"C:\a&b|c^d>e<f.mp4",
        r"C:\%PATH%\!VAR!.mp4",
        r"C:\Видео\клип съёмка.mp4",
        r"C:\mes films\l'été, [1].mp4",
    ];

    /// Un chemin de média part en argument SÉPARÉ, mot pour mot.
    ///
    /// C'est la propriété que l'audit de SV-212 a prouvée et que rien ne
    /// tenait : `std::process::Command` ne passe par aucun interpréteur,
    /// donc `;`, `$(`, `` ` ``, `&`, `|` et `%VAR%` sont inertes — mais
    /// seulement tant que personne ne construit la ligne à la main. Un
    /// `format!("-i {}", …)` ici ferait tomber cette épreuve, et c'est
    /// tout ce qu'elle garde.
    ///
    /// Elle asserte la liste ENTIÈRE, non la seule présence du chemin :
    /// un `-i` collé à son chemin donnerait un seul élément, que
    /// `contains` laisserait passer.
    #[test]
    fn a_media_path_leaves_as_one_argument_word_for_word() {
        let mut labels = Labels::default();
        let mut graph = FilterGraph::new((labels.video(), labels.audio()));
        graph.inputs = HOSTILE
            .iter()
            .map(|p| Input::File(PathBuf::from(p)))
            .collect();

        let args = inputs(&graph);

        let mut attendus: Vec<&str> = Vec::with_capacity(HOSTILE.len() * 2);
        for chemin in HOSTILE {
            attendus.push("-i");
            attendus.push(chemin);
        }
        assert_eq!(args, attendus, "un chemin de média a été réécrit");
    }

    /// Une source `lavfi` part sous ses trois drapeaux, la description
    /// entière en un mot : elle porte des `=` et des `:` qu'aucun
    /// découpage ne doit prendre pour des séparateurs d'arguments.
    #[test]
    fn a_lavfi_source_keeps_its_description_in_one_word() {
        let mut labels = Labels::default();
        let mut graph = FilterGraph::new((labels.video(), labels.audio()));
        graph.inputs = vec![Input::Lavfi("color=c=black:s=16x16:d=1".to_owned())];

        assert_eq!(
            inputs(&graph),
            ["-f", "lavfi", "-i", "color=c=black:s=16x16:d=1"]
        );
    }

    /// Tue : une image fixe ouverte sans boucle, qui ne donnerait qu'une
    /// trame au clip qui la pose pour plusieurs secondes.
    #[test]
    fn a_still_image_is_opened_in_a_loop() {
        let mut labels = Labels::default();
        let mut graph = FilterGraph::new((labels.video(), labels.audio()));
        graph.inputs = vec![Input::Still(PathBuf::from("logo.png"))];

        assert_eq!(inputs(&graph), ["-loop", "1", "-i", "logo.png"]);
    }

    #[test]
    fn an_image_sequence_opens_at_its_rate_from_its_first_number() {
        let mut labels = Labels::default();
        let mut graph = FilterGraph::new((labels.video(), labels.audio()));
        graph.inputs = vec![Input::Sequence {
            pattern: PathBuf::from("frames/%05d.png"),
            sequence: svarog_media::ImageSequence {
                first: 1,
                frames: 48,
                rate: svarog_timeline::FrameRate::FPS_24,
            },
        }];
        let opened = [
            "-framerate",
            "24/1",
            "-start_number",
            "1",
            "-i",
            "frames/%05d.png",
        ];
        assert_eq!(inputs(&graph), opened);
    }

    /// Un brouillon presse l'encodeur logiciel, un envoi le laisse, et un
    /// encodeur matériel ne reçoit pas un réglage qu'il refuserait.
    #[test]
    fn a_draft_hurries_the_software_encoder_only() {
        let words = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();
        let x264 = words(&["-c:v", "libx264", "-crf", "28"]);
        let nvenc = words(&["-c:v", "h264_nvenc"]);
        assert_eq!(
            paced(x264.clone(), Pace::Draft),
            words(&["-c:v", "libx264", "-crf", "28", "-preset", "ultrafast"])
        );
        assert_eq!(paced(x264.clone(), Pace::Delivery), x264);
        assert_eq!(paced(nvenc.clone(), Pace::Draft), nvenc);
    }
}
