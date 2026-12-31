//! Les médias de l'épisode, faits par `ffmpeg -f lavfi` : aucun fichier
//! binaire dans le dépôt, aucun média du poste.

use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use svarog_media::{BinariesError, FfmpegBinaries};
use svarog_platform::config::{Config, Sources};

/// Les fichiers de l'épisode, sous le dossier de l'épreuve.
pub struct Files {
    /// L'image, 8 s, sans son.
    pub video: PathBuf,
    /// Les quatre répliques, 0,9 s chacune.
    pub voices: Vec<PathBuf>,
    /// La musique, 10 s.
    pub music: PathBuf,
    /// Les bruitages, 8 s.
    pub effects: PathBuf,
}

/// Le ffmpeg du poste, ou `None` s'il manque et que l'épreuve peut sauter.
///
/// # Errors
///
/// Un ffmpeg absent sous `SVAROG_REQUIRE_FFMPEG`, ou une configuration
/// illisible.
pub fn ffmpeg(test: &str) -> Result<Option<FfmpegBinaries>, Box<dyn StdError>> {
    let env = std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect();
    let config = Config::load(&Sources { env, file: None })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let skipped = match runtime.block_on(FfmpegBinaries::discover(&config)) {
        Ok(binaries) => return Ok(Some(binaries)),
        Err(BinariesError::NotFound { .. }) => "ffmpeg absent".to_owned(),
        Err(other) => format!("ffmpeg inutilisable : {other}"),
    };
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(format!("{test} : {skipped}, et SVAROG_REQUIRE_FFMPEG est posée").into());
    }
    eprintln!("{test} : {skipped}, non joué");
    Ok(None)
}

/// Les médias de l'épisode, écrits sous `dir`.
///
/// # Errors
///
/// Un ffmpeg qui échoue sur l'un d'eux.
pub fn make(binaries: &FfmpegBinaries, dir: &Path) -> Result<Files, Box<dyn StdError>> {
    let files = Files {
        video: dir.join("image.mp4"),
        voices: (1..=4).map(|n| dir.join(format!("voix-{n}.wav"))).collect(),
        music: dir.join("musique.wav"),
        effects: dir.join("bruitages.wav"),
    };
    let image = "testsrc=size=360x640:rate=25";
    let h264 = [
        "-c:v",
        "libx264",
        "-preset",
        "ultrafast",
        "-pix_fmt",
        "yuv420p",
    ];
    lavfi(binaries, (image, "8"), &h264, &files.video)?;
    for (n, voice) in files.voices.iter().enumerate() {
        let tone = format!("sine=frequency={}:sample_rate=48000", 300 + 100 * n);
        lavfi(binaries, (&tone, "0.9"), &[], voice)?;
    }
    let music = "sine=frequency=220:sample_rate=48000";
    lavfi(binaries, (music, "10"), &[], &files.music)?;
    let noise = "anoisesrc=amplitude=0.05:sample_rate=48000";
    lavfi(binaries, (noise, "8"), &[], &files.effects)?;
    Ok(files)
}

/// Un `ffmpeg` de source lavfi `source` longue de `seconds`, de réglages
/// `output`, vers `path`.
pub fn lavfi(
    binaries: &FfmpegBinaries,
    (source, seconds): (&str, &str),
    output: &[&str],
    path: &Path,
) -> Result<(), Box<dyn StdError>> {
    let status = Command::new(binaries.ffmpeg())
        .args(["-v", "error", "-y"])
        .args(["-f", "lavfi", "-i", source, "-t", seconds])
        .args(output)
        .arg(path)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg n'a pas écrit {} : {status}", path.display()).into());
    }
    Ok(())
}
