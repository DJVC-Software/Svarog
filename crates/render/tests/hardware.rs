//! La détection des encodeurs matériels sur le ffmpeg du poste
//! (docs/INGENIERIE.md § 3.5), et ce que le rendu en fait, dans les deux
//! cas que le critère de SV-083 nomme. Sans encodeur — un runner de CI,
//! un poste sans pilote —, la détection est vide, les arguments d'une
//! sortie qui préfère le matériel sont ceux de `libx264` et le journal le
//! dit en `info`. Avec un encodeur, il figure dans les arguments, le
//! journal le nomme, et ces arguments encodent vraiment cinq trames vers
//! un fichier, code de sortie zéro. Le poste décide du cas ; le test passe
//! dans les deux et dit lequel sur stderr.
//!
//! Le journal est capturé sur le fil du test, sous `svarog_render=info`,
//! et relu ligne à ligne (`common/journal.rs`). Le ffmpeg est
//! celui que `media` trouve et vérifie (`tests/common`) ;
//! sans ffmpeg utilisable sur ce poste, le test le dit sur stderr et rend
//! `Ok(())`, comme `tests/graph.rs`.

// Le cas du poste se dit au lecteur du journal de test ; l'abonné du test
// ne capture que le crate, stderr est ce qu'il reste.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::ffi::OsString;
use std::fs;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use svarog_media::FfmpegBinaries;
use svarog_render::{
    AudioCodec, Container, Crf, Encoding, HardwareEncoders, OutputPreset, RateControl,
    RenderOutput, VideoCodec,
};

mod common;

use common::journal::Journal;

type TestResult = Result<(), Box<dyn StdError>>;

/// Les arguments sur une ligne, comme le journal les montre.
fn text(args: &[OsString]) -> String {
    args.iter()
        .map(|arg| arg.to_string_lossy())
        .collect::<Vec<_>>()
        .join(" ")
}

/// Une sortie qui préfère le matériel ; `YouTube` en H.264, et un H.265
/// sur mesure en Matroska, le seul autre codec qu'un candidat produit.
fn outputs() -> Result<[RenderOutput; 2], Box<dyn StdError>> {
    let h265 = Encoding::new(
        VideoCodec::H265(RateControl::Crf(Crf::new(28)?)),
        AudioCodec::Pcm16,
        Container::Mkv,
    )?;
    Ok([
        RenderOutput {
            path: PathBuf::from("final.mp4"),
            preset: OutputPreset::YouTube1080p,
            prefer_hardware: true,
            subtitles: None,
            fit: svarog_render::Fit::Exact,
        },
        RenderOutput {
            path: PathBuf::from("final.mkv"),
            preset: OutputPreset::Custom(h265),
            prefer_hardware: true,
            subtitles: None,
            fit: svarog_render::Fit::Exact,
        },
    ])
}

/// Encode cinq trames de `testsrc` et une seconde de `sine` avec `args`,
/// tels que l'adaptateur les placera entre ses entrées et le fichier :
/// code de sortie zéro et un fichier qui n'est pas vide.
fn encode_five_frames(binaries: &FfmpegBinaries, args: &[OsString], file: &Path) -> TestResult {
    let output = Command::new(binaries.ffmpeg())
        .args(["-hide_banner", "-nostdin", "-v", "error", "-y"])
        .args([
            "-f",
            "lavfi",
            "-i",
            "testsrc=size=320x240:rate=25:duration=1",
        ])
        .args([
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=440:sample_rate=48000:duration=1",
        ])
        .args(["-frames:v", "5"])
        .args(args)
        .arg(file)
        .stdin(Stdio::null())
        .output()?;
    if !output.status.success() {
        return Err(format!(
            "ffmpeg {} sur `{}` :\n{}",
            output.status,
            text(args),
            String::from_utf8_lossy(&output.stderr)
        )
        .into());
    }
    assert!(
        fs::metadata(file)?.len() > 0,
        "{} : rien d'écrit",
        file.display()
    );
    Ok(())
}

/// Sans encodeur : la ligne du repli, aucun encodeur retenu, et les
/// arguments de chaque sortie sont ceux de son preset, `libx264` ou
/// `libx265` en tête.
fn assert_software_fallback(
    hardware: &HardwareEncoders,
    lines: &[String],
    outputs: &[RenderOutput],
) {
    assert_eq!(
        Journal::lines_with(lines, "INFO", "aucun encodeur matériel").len(),
        1,
        "{lines:#?}"
    );
    assert!(
        Journal::lines_with(lines, "INFO", "encodeur matériel retenu").is_empty(),
        "{lines:#?}"
    );
    for (output, software) in outputs.iter().zip(["libx264", "libx265"]) {
        let args = text(&hardware.args_for(output));
        assert!(args.starts_with(&format!("-c:v {software} ")), "{args}");
        assert_eq!(hardware.args_for(output), output.preset.args());
    }
}

/// Avec au moins un encodeur : pas de ligne de repli, et pour chaque
/// sortie dont le codec a un encodeur retenu, il ouvre les arguments, le
/// journal le nomme, et les arguments encodent vraiment.
fn assert_retained_encoders_encode(
    binaries: &FfmpegBinaries,
    hardware: &HardwareEncoders,
    lines: &[String],
    outputs: &[RenderOutput],
) -> TestResult {
    assert!(
        Journal::lines_with(lines, "INFO", "aucun encodeur matériel").is_empty(),
        "{lines:#?}"
    );
    let dir = std::env::temp_dir().join(format!("svarog-render-hardware-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let mut proven = 0;
    for output in outputs {
        let Some(encoder) = hardware.pick(output.preset.encoding().video()) else {
            continue;
        };
        let args = hardware.args_for(output);
        assert!(
            text(&args).starts_with(&format!("-c:v {encoder} ")),
            "{}",
            text(&args)
        );
        let retained = Journal::lines_with(lines, "INFO", "encodeur matériel retenu");
        assert!(
            retained.iter().any(|line| line.contains(encoder.name())),
            "{lines:#?}"
        );
        let file = dir.join(output.path.file_name().ok_or("sortie sans nom")?);
        encode_five_frames(binaries, &args, &file)?;
        eprintln!("hardware : {encoder} a encodé {}", file.display());
        proven += 1;
    }
    fs::remove_dir_all(&dir)?;
    assert!(
        proven > 0,
        "chaque candidat produit du H.264 ou du H.265 : un encodeur retenu en encode un"
    );
    Ok(())
}

#[test]
fn detection_falls_back_to_software_or_names_an_encoder_that_really_encodes() -> TestResult {
    let Some(binaries) = common::ffmpeg("hardware")? else {
        return Ok(());
    };
    let (hardware, lines) =
        Journal::capture("svarog_render=info", || HardwareEncoders::detect(&binaries));
    let outputs = outputs()?;
    if hardware.is_empty() {
        assert_software_fallback(&hardware, &lines, &outputs);
        eprintln!("hardware : aucun encodeur matériel sur ce poste, repli logiciel vérifié");
        return Ok(());
    }
    assert_retained_encoders_encode(&binaries, &hardware, &lines, &outputs)
}
