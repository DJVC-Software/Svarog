//! Les médias de l'épisode entier (SV-434), faits par `ffmpeg -f lavfi` :
//! un rendu en suite d'images, d'un seul tenant, comme Blender l'écrit,
//! que la recette coupe en ses deux plans (SV-474), quatre répliques, une
//! musique à 120 BPM. Les bruitages viennent de la bibliothèque (SV-476).

use std::error::Error as StdError;
use std::fs;
use std::path::{Path, PathBuf};

use svarog_media::FfmpegBinaries;

use crate::media::lavfi;

/// Les fichiers de l'épisode, sous le dossier de l'épreuve.
pub struct Episode {
    /// Le motif `…/%05d.png` du rendu, 8 s : les deux plans, et la marge
    /// de leur transition, puisque chacun continue dans l'autre.
    pub render: PathBuf,
    /// Les quatre répliques, 0,9 s chacune.
    pub voices: Vec<PathBuf>,
    /// La musique : des clics à 120 BPM depuis 0,25 s, dix secondes.
    pub music: PathBuf,
}

/// Les médias de l'épisode, écrits sous `dir`.
///
/// # Errors
///
/// Un ffmpeg qui échoue sur l'un d'eux.
pub fn make(binaries: &FfmpegBinaries, dir: &Path) -> Result<Episode, Box<dyn StdError>> {
    let folder = dir.join("rendu");
    fs::create_dir_all(&folder)?;
    let render = folder.join("%05d.png");
    lavfi(
        binaries,
        ("testsrc=size=540x960:rate=25", "8"),
        &[],
        &render,
    )?;
    let episode = Episode {
        render,
        voices: (1..=4).map(|n| dir.join(format!("N{n}.wav"))).collect(),
        music: dir.join("musique.wav"),
    };
    for (n, voice) in episode.voices.iter().enumerate() {
        let tone = format!("sine=frequency={}:sample_rate=48000", 300 + 100 * n);
        lavfi(binaries, (&tone, "0.9"), &[], voice)?;
    }
    // Les clics des épreuves de `snap` (SV-452) : un temps toutes les
    // 0,5 s depuis 0,25 s, que l'analyse des temps reconnaît.
    let clicks = "aevalsrc=exprs='0.8*sin(2*PI*1000*t)*exp(-mod(t-0.25\\,0.5)/0.005)\
                  *gte(t\\,0.25)':s=48000";
    lavfi(binaries, (clicks, "10"), &[], &episode.music)?;
    Ok(episode)
}
