//! L'image d'une trame (SV-149) sur un vrai ffmpeg : ce que
//! [`FfmpegFrameEncoder`] rend se relit par ffmpeg et ffprobe, jamais par
//! le code qui l'a écrite.
//!
//! **Les trames sont faites ici, en mémoire** : un motif où chaque pixel a
//! sa couleur, et du bruit. Le motif dit si l'image est *cette* trame —
//! relue, elle doit rester proche du motif et loin de son négatif, quelle
//! que soit la perte. Le bruit est le pire cas d'un encodeur : c'est sur
//! lui que la qualité doit céder pour tenir sous un plafond.
//!
//! **Aucune qualité attendue n'est écrite ici.** Ce qui se juge est
//! relatif : une image rendue sous un plafond plus bas que la première
//! essayée a une qualité moindre et tient dessous ; sous un plafond
//! qu'aucune ne tient, elle est la plus légère et passe quand même.

// Une épreuve non jouée se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::process::{Command, Stdio};
use std::time::Duration;

use bytes::Bytes;
use svarog_media::{FfmpegBinaries, Frame, FrameLayout, PixelFormat, ThumbnailFormat};
use svarog_render::{FfmpegFrameEncoder, FrameEncoder};
use svarog_timeline::Timecode;

mod common;

type TestResult = Result<(), Box<dyn StdError>>;

/// Le plafond de l'outil `preview` (ADR 0007), recopié : c'est sous lui
/// que l'image doit tenir.
const CEILING: usize = 256 * 1024;

/// Délai d'un essai : aucun n'en approche.
const TIMEOUT: Duration = Duration::from_secs(30);

/// Une trame RGBA opaque de `width × height` dont chaque pixel vaut ce que
/// `paint` lui donne.
fn painted(
    width: u32,
    height: u32,
    paint: impl Fn(u32, u32) -> [u8; 3],
) -> Result<Frame, Box<dyn StdError>> {
    let layout = FrameLayout {
        width,
        height,
        format: PixelFormat::Rgba8,
    };
    let mut data = Vec::with_capacity(layout.byte_len());
    for y in 0..height {
        for x in 0..width {
            let [r, g, b] = paint(x, y);
            data.extend_from_slice(&[r, g, b, 255]);
        }
    }
    Ok(Frame::new(layout, Bytes::from(data), Timecode::new(0, 1)?)?)
}

/// Un motif lisse : deux dégradés croisés et des bandes, de quoi qu'une
/// image relue se reconnaisse sans être exacte.
fn pattern(x: u32, y: u32) -> [u8; 3] {
    let band = if (x / 40 + y / 30).is_multiple_of(2) {
        40
    } else {
        200
    };
    [low_byte(x), low_byte(y), band]
}

/// Les huit bits du bas, que la troncature dit voulue.
fn low_byte(value: u32) -> u8 {
    u8::try_from(value % 256).unwrap_or_default()
}

/// Du bruit, toujours le même : un xorshift sur la position.
fn noise(x: u32, y: u32) -> [u8; 3] {
    let mut state = (x.wrapping_mul(73_856_093) ^ y.wrapping_mul(19_349_663)) | 1;
    let mut next = || {
        state ^= state << 13;
        state ^= state >> 17;
        state ^= state << 5;
        low_byte(state)
    };
    [next(), next(), next()]
}

/// L'écart moyen, canal par canal, entre deux tampons RGBA de même
/// longueur, l'alpha ignoré.
fn mean_gap(left: &[u8], right: &[u8]) -> u64 {
    let pairs = left.as_chunks::<4>().0.iter().zip(right.as_chunks::<4>().0);
    let (sum, count) = pairs.fold((0_u64, 0_u64), |(sum, count), (a, b)| {
        let gap: u64 = a
            .iter()
            .zip(b)
            .take(3)
            .map(|(p, q)| u64::from(p.abs_diff(*q)))
            .sum();
        (sum + gap, count + 3)
    });
    sum / count.max(1)
}

/// `bytes` écrit dans `dir` sous `name`, pour que ffmpeg et ffprobe le
/// lisent comme un fichier quelconque.
fn written(dir: &Path, name: &str, bytes: &[u8]) -> Result<std::path::PathBuf, Box<dyn StdError>> {
    let path = dir.join(name);
    fs::write(&path, bytes)?;
    Ok(path)
}

/// La sortie standard d'un programme, ou son stderr en erreur.
fn stdout_of(mut command: Command, what: &str) -> Result<Vec<u8>, Box<dyn StdError>> {
    let output = command.stdin(Stdio::null()).output()?;
    if !output.status.success() {
        let stderr = String::from_utf8_lossy(&output.stderr);
        return Err(format!("{what} : {} :\n{stderr}", output.status).into());
    }
    Ok(output.stdout)
}

/// Le codec et les dimensions que ffprobe lit dans `file` : `webp,480,270`.
fn probed(binaries: &FfmpegBinaries, file: &Path) -> Result<String, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffprobe());
    command.args([
        "-v",
        "error",
        "-show_entries",
        "stream=codec_name,width,height",
    ]);
    command.args(["-of", "csv=p=0"]).arg(file);
    Ok(String::from_utf8(stdout_of(command, "sonde")?)?
        .trim()
        .to_owned())
}

/// L'image de `file` décodée par ffmpeg, en RGBA.
fn decoded(binaries: &FfmpegBinaries, file: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command
        .args(["-hide_banner", "-v", "error", "-i"])
        .arg(file);
    command.args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"]);
    stdout_of(command, "décodage")
}

fn encoder(binaries: &FfmpegBinaries, format: ThumbnailFormat) -> FfmpegFrameEncoder {
    FfmpegFrameEncoder::new(binaries.ffmpeg().to_path_buf(), format, TIMEOUT)
}

/// L'image WebP d'une trame a ses dimensions, se lit comme du WebP, tient
/// sous le plafond, et relue, c'est cette trame : plus proche d'elle, de
/// loin, que de son négatif.
///
/// Mutations qui la font tomber : la largeur et la hauteur interverties
/// dans `-s` (ffprobe lit 270 × 480), la trame lue comme du `rgb24` (une
/// autre image, et des octets en trop).
#[test]
fn a_webp_picture_is_the_frame_at_its_dimensions_under_the_ceiling() -> TestResult {
    let Some(binaries) = common::ffmpeg("picture_webp")? else {
        return Ok(());
    };
    let dir = common::temp_dir("picture-webp")?;
    let frame = painted(480, 270, pattern)?;
    let negative = painted(480, 270, |x, y| pattern(x, y).map(|value| 255 - value))?;
    let picture = encoder(&binaries, ThumbnailFormat::WebP).encode(&frame, CEILING)?;
    assert_eq!(picture.format, ThumbnailFormat::WebP);
    assert!(
        picture.bytes.len() <= CEILING,
        "{} octets",
        picture.bytes.len()
    );
    assert_eq!(picture.bytes.get(..4), Some(b"RIFF".as_slice()));
    assert_eq!(picture.bytes.get(8..12), Some(b"WEBP".as_slice()));
    let file = written(&dir, "motif.webp", &picture.bytes)?;
    assert_eq!(probed(&binaries, &file)?, "webp,480,270");
    let relu = decoded(&binaries, &file)?;
    assert_eq!(relu.len(), frame.data.len(), "octets relus");
    let near = mean_gap(&relu, &frame.data);
    let far = mean_gap(&relu, &negative.data);
    assert!(
        near * 10 < far,
        "écart {near} à la trame, {far} à son négatif"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Sous un plafond que la première qualité dépasse, la qualité cède et
/// l'image tient ; sous un plafond qu'aucune ne tient, la plus légère est
/// rendue quand même, et c'est à l'appelant de la refuser.
///
/// Mutation qui la fait tomber : la boucle des qualités qui s'arrête
/// après le premier essai (`ffmpeg/picture.rs`, `fitted`).
#[test]
fn the_quality_gives_way_until_the_picture_fits_under_the_ceiling() -> TestResult {
    let Some(binaries) = common::ffmpeg("picture_quality")? else {
        return Ok(());
    };
    let frame = painted(480, 270, noise)?;
    let encoder = encoder(&binaries, ThumbnailFormat::WebP);
    let roomy = encoder.encode(&frame, usize::MAX)?;
    let first = roomy.quality.ok_or("WebP sans qualité")?;
    let ceiling = roomy.bytes.len().saturating_sub(1);
    let fitted = encoder.encode(&frame, ceiling)?;
    let lowered = fitted.quality.ok_or("WebP sans qualité")?;
    assert!(lowered < first, "qualité {lowered} après {first}");
    assert!(
        fitted.bytes.len() <= ceiling,
        "{} octets",
        fitted.bytes.len()
    );
    let squeezed = encoder.encode(&frame, 0)?;
    let lowest = squeezed.quality.ok_or("WebP sans qualité")?;
    assert!(lowest <= lowered, "qualité {lowest} sous un plafond nul");
    assert!(!squeezed.bytes.is_empty(), "une image, même trop lourde");
    Ok(())
}

/// Là où le ffmpeg du poste n'écrit pas le WebP, l'image est un PNG sans
/// perte : relue, c'est la trame au pixel près, et elle ne porte aucune
/// qualité.
///
/// Mutation qui la fait tomber : le format PNG encodé par la boucle WebP
/// (`encode`, bras `Png`).
#[test]
fn a_png_picture_carries_the_frame_without_loss() -> TestResult {
    let Some(binaries) = common::ffmpeg("picture_png")? else {
        return Ok(());
    };
    let dir = common::temp_dir("picture-png")?;
    let frame = painted(64, 36, noise)?;
    let picture = encoder(&binaries, ThumbnailFormat::Png).encode(&frame, CEILING)?;
    assert_eq!(
        (picture.format, picture.quality),
        (ThumbnailFormat::Png, None)
    );
    let file = written(&dir, "bruit.png", &picture.bytes)?;
    assert_eq!(probed(&binaries, &file)?, "png,64,36");
    assert!(
        decoded(&binaries, &file)? == frame.data.as_ref(),
        "le PNG relu n'est pas la trame"
    );
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
