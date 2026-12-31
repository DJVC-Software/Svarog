//! Le texte d'un [`FilterGraph`] lu par un vrai ffmpeg
//! (docs/INGENIERIE.md § 3.5) : les sources sont `lavfi`, rien n'est
//! écrit (`-f null`), et le code de sortie dit si le graphe a été accepté
//! — étiquettes, liaisons, et l'échappement en deux niveaux d'un
//! `drawtext` dont le texte porte `:` et `'` et dont la police est un
//! chemin.
//!
//! Le ffmpeg est celui que `media` trouve et vérifie
//! ([`FfmpegBinaries::discover`]) ; le processus part par
//! `std::process`, comme l'adaptateur (SV-079) le fera derrière
//! `platform::process`, avec les mêmes arguments. Sans ffmpeg utilisable
//! sur ce poste — absent, trop ancien, ou sans `drawtext` —, les tests le
//! disent sur stderr et rendent `Ok(())`, comme ceux de `media`.

// Un graphe non évalué se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::path::PathBuf;
use std::process::{Command, Stdio};

use svarog_media::FfmpegBinaries;
use svarog_render::{FilterGraph, FilterNode, Input, Labels};

mod common;

type TestResult = Result<(), Box<dyn StdError>>;

const TESTSRC: &str = "testsrc=duration=1:size=320x240:rate=25";

/// Une police du poste, par son chemin : c'est lui que `fontfile=` doit
/// faire passer, avec son `:` de lecteur et ses `\` sous Windows.
fn font_file() -> Option<PathBuf> {
    let windows = std::env::var_os("SystemRoot")
        .map_or_else(|| PathBuf::from(r"C:\Windows"), PathBuf::from)
        .join("Fonts")
        .join("arial.ttf");
    [
        windows,
        PathBuf::from("/usr/share/fonts/truetype/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/dejavu/DejaVuSans.ttf"),
        PathBuf::from("/usr/share/fonts/TTF/DejaVuSans.ttf"),
        PathBuf::from("/System/Library/Fonts/Supplemental/Arial.ttf"),
        PathBuf::from("/Library/Fonts/Arial.ttf"),
    ]
    .into_iter()
    .find(|candidate| candidate.is_file())
}

/// L'option de police de `drawtext` : un fichier s'il y en a un, sinon
/// `fontconfig` par le nom d'une famille.
fn font_option() -> (String, String) {
    if let Some(path) = font_file() {
        return ("fontfile".to_owned(), path.display().to_string());
    }
    eprintln!("graph : aucune police connue sur ce poste, `font=Sans` par fontconfig");
    ("font".to_owned(), "Sans".to_owned())
}

/// Lance `graph` sur ses entrées vers `-f null`, comme l'adaptateur le
/// fera : les `-i` d'abord, le graphe, ses deux sorties en `-map`.
fn launch(binaries: &FfmpegBinaries, graph: &FilterGraph) -> TestResult {
    graph.validate()?;
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error"]);
    for input in &graph.inputs {
        match input {
            Input::File(path) => command.arg("-i").arg(path),
            Input::Still(path) => command.args(["-loop", "1", "-i"]).arg(path),
            Input::Sequence { pattern, sequence } => {
                let rate = format!("{}/{}", sequence.rate.num(), sequence.rate.den());
                command.args(["-framerate", &rate, "-start_number"]);
                command
                    .arg(sequence.first.to_string())
                    .arg("-i")
                    .arg(pattern)
            }
            Input::Lavfi(description) => command.args(["-f", "lavfi", "-i", description]),
        };
    }
    let text = graph.to_string();
    command.args(["-filter_complex", &text]);
    command.args(["-map", &graph.outputs.0.to_string()]);
    command.args(["-map", &graph.outputs.1.to_string()]);
    command.args(["-f", "null", "-"]);
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(());
    }
    Err(format!(
        "ffmpeg {} sur `{text}` :\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    )
    .into())
}

#[test]
fn drawtext_with_a_colon_and_an_apostrophe_in_the_text_is_accepted_by_ffmpeg() -> TestResult {
    let Some(binaries) = common::ffmpeg("graph")? else {
        return Ok(());
    };
    let mut labels = Labels::default();
    let (video, audio) = (labels.video(), labels.audio());
    let mut graph = FilterGraph::new((video, audio));
    let source = graph.add_input(Input::Lavfi(TESTSRC.to_owned()));
    let (font_key, font_value) = font_option();
    graph.nodes.push(FilterNode::new(
        "drawtext",
        [
            ("text", "Svarog: it's 12:30, \"go\""),
            (font_key.as_str(), font_value.as_str()),
            ("fontsize", "24"),
            ("fontcolor", "white"),
            ("x", "10"),
            ("y", "10"),
        ],
        [source.video(0).into()],
        [video.into()],
    ));
    graph.nodes.push(FilterNode::new(
        "sine",
        [("frequency", "440"), ("duration", "1")],
        [],
        [audio.into()],
    ));
    launch(&binaries, &graph)
}

#[test]
fn scale_then_overlay_of_two_lavfi_sources_is_accepted_by_ffmpeg() -> TestResult {
    let Some(binaries) = common::ffmpeg("graph")? else {
        return Ok(());
    };
    let mut labels = Labels::default();
    let (scaled, video, audio) = (labels.video(), labels.video(), labels.audio());
    let mut graph = FilterGraph::new((video, audio));
    let background = graph.add_input(Input::Lavfi(TESTSRC.to_owned()));
    let badge = graph.add_input(Input::Lavfi(
        "color=c=red:size=64x64:rate=25:duration=1".to_owned(),
    ));
    graph.nodes.push(FilterNode::new(
        "scale",
        [("w", "640"), ("h", "480")],
        [background.video(0).into()],
        [scaled.into()],
    ));
    graph.nodes.push(FilterNode::new(
        "overlay",
        [("x", "10"), ("y", "10")],
        [scaled.into(), badge.video(0).into()],
        [video.into()],
    ));
    graph.nodes.push(FilterNode::new(
        "anullsrc",
        [("r", "48000"), ("cl", "mono"), ("d", "1")],
        [],
        [audio.into()],
    ));
    launch(&binaries, &graph)
}
