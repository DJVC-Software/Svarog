//! Une image fixe importée comme un média (SV-401) : sa durée nominale,
//! sa vignette, sa bande et sa trame à un instant quelconque, par le vrai
//! ffmpeg. Le png est écrit par `ffmpeg -f lavfi` dans un dossier à lui.

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroU8;
use std::path::PathBuf;
use std::process;
use std::time::Duration;

use svarog_media::{
    FfmpegFrameSource, FfmpegThumbnailer, FfprobeProber, FrameSize, FrameSource, MediaIndex,
    ThumbnailFormat, Thumbnailer,
};
use svarog_timeline::{IdGen, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un logo rouge de 64 × 48 dans un dossier neuf ; `None` sans ffmpeg.
fn logo() -> Result<Option<(PathBuf, PathBuf)>, Box<dyn StdError>> {
    let dir = std::env::temp_dir().join(format!("svarog-media-still-{}", process::id()));
    fs::create_dir_all(&dir)?;
    let file = dir.join("logo.png");
    let Ok(status) = process::Command::new("ffmpeg")
        .args([
            "-v",
            "error",
            "-y",
            "-f",
            "lavfi",
            "-i",
            "color=c=red:s=64x48",
        ])
        .args(["-frames:v", "1"])
        .arg(&file)
        .status()
    else {
        return Ok(None);
    };
    if !status.success() {
        return Err("le logo ne s'écrit pas".into());
    }
    Ok(Some((dir, file)))
}

/// Tue : un png refusé faute de durée, une vignette cherchée à 10 % de
/// vingt-quatre heures sans boucle, ou une trame d'aperçu introuvable
/// après la première.
#[test]
fn a_png_imports_as_a_still_and_is_read_at_any_instant() -> TestResult {
    let Some((dir, file)) = logo()? else {
        return Ok(());
    };
    let prober = || FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober(), &mut IdGen::new(), &file)?;
    let entry = index.entry(id).ok_or("logo absent de l'index")?;
    assert!(entry.info.is_still());
    assert_eq!(entry.info.duration, Timecode::new(86_400, 1)?);
    let thumbnailer = FfmpegThumbnailer::new(
        PathBuf::from("ffmpeg"),
        ThumbnailFormat::Png,
        Duration::from_secs(30),
    );
    let thumbnail = dir.join("vignette.png");
    thumbnailer.write_thumbnail(entry, &thumbnail)?;
    assert!(thumbnail.is_file());
    let strip = dir.join("bande.png");
    let three = NonZeroU8::new(3).ok_or("compte nul")?;
    thumbnailer.write_strip(entry, three, &strip)?;
    assert!(strip.is_file());
    let source = FfmpegFrameSource::new(PathBuf::from("ffmpeg"), prober(), Duration::from_secs(30));
    let frame = source.frame_at(&file, Timecode::new(3_600, 1)?, FrameSize::Thumbnail)?;
    let red = frame.data.get(..3).ok_or("trame vide")?;
    assert!(red[0] > 220 && red[1] < 35 && red[2] < 35, "{red:?}");
    fs::remove_dir_all(dir)?;
    Ok(())
}
