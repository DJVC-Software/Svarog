//! Ce que le poste apporte à l'épreuve : le ffmpeg que le serveur
//! trouvera, une police que l'index du poste connaît, et les deux gestes
//! ffmpeg qui encadrent le rendu — écrire le fond, relire une trame.

use std::error::Error as StdError;
use std::path::Path;
use std::process::{Command, Stdio};

use svarog_media::{BinariesError, FfmpegBinaries};
use svarog_platform::config::{Config, Sources};
use svarog_render::FontIndex;

/// Largeur de l'image, en pixels : celle du projet, du fond et du
/// préréglage `youtube_1080p`. Aucune mise à l'échelle ne sépare donc ce
/// que l'épreuve pose de ce qu'elle relit.
pub const WIDTH: usize = 1920;

/// Hauteur de l'image, en pixels ; voir [`WIDTH`].
pub const HEIGHT: usize = 1080;

/// Les familles qu'un poste porte à peu près toujours : celle de Windows,
/// puis les deux des distributions — la liste de
/// `crates/render/tests/text.rs`.
const FAMILIES: [&str; 3] = ["Arial", "DejaVu Sans", "Liberation Sans"];

/// Gris uni du fond : sombre, pour que le blanc du texte s'en détache,
/// mais pas noir, pour qu'un rendu noir de bout en bout se distingue du
/// fond (`main.rs`).
const BACKGROUND: &str = "0x505050";

/// Le poste, tel que l'épreuve le joue.
pub struct Machine {
    binaries: FfmpegBinaries,
    /// La police du calque, la première de [`FAMILIES`] que le poste
    /// connaît.
    pub family: &'static str,
}

/// Le poste sait-il jouer l'épreuve `test` ?
///
/// `None` : pas de ffmpeg utilisable, et `SVAROG_REQUIRE_FFMPEG` n'est
/// pas posée — c'est dit sur stderr.
///
/// # Errors
///
/// Sous `SVAROG_REQUIRE_FFMPEG`, un ffmpeg absent. Et **toujours** une
/// police absente : l'épreuve dessine un texte, et un poste qui n'a
/// aucune des trois familles ne peut rien en prouver. Elle le dit au lieu
/// de passer à vide.
pub fn machine(test: &str) -> Result<Option<Machine>, Box<dyn StdError>> {
    let Some(binaries) = ffmpeg(test)? else {
        return Ok(None);
    };
    // L'index que le serveur lira au premier rendu (`FfmpegRenderer::new`),
    // relu ici du même poste : la famille retenue est celle que le
    // compilateur résoudra.
    let fonts = FontIndex::detect();
    let family = FAMILIES
        .into_iter()
        .find(|family| fonts.resolve(family).is_some())
        .ok_or_else(|| {
            format!(
                "{test} : aucune des polices {FAMILIES:?} n'est connue de l'index des \
                 polices de ce poste ; l'épreuve dessine un texte et dépend de l'une d'elles"
            )
        })?;
    Ok(Some(Machine { binaries, family }))
}

/// Le ffmpeg que le serveur trouvera : la configuration lue du même
/// environnement que le binaire (`SVAROG_FFMPEG_DIR`, puis le `PATH`).
///
/// La règle de saut est celle de `crates/render/tests/common/mod.rs` :
/// sans `SVAROG_REQUIRE_FFMPEG`, un poste nu saute ; avec elle, son saut
/// est un échec.
fn ffmpeg(test: &str) -> Result<Option<FfmpegBinaries>, Box<dyn StdError>> {
    let config = Config::load(&Sources {
        env: environment(),
        file: None,
    })?;
    let runtime = tokio::runtime::Builder::new_current_thread()
        .enable_all()
        .build()?;
    let skipped = match runtime.block_on(FfmpegBinaries::discover(&config)) {
        Ok(binaries) => return Ok(Some(binaries)),
        Err(BinariesError::NotFound { .. }) => "ffmpeg absent".to_owned(),
        Err(BinariesError::TooOld { found, required }) => format!("ffmpeg {found} sous {required}"),
        Err(BinariesError::MissingFilter { name }) => format!("filtre {name} absent de ce ffmpeg"),
        Err(other) => return Err(other.into()),
    };
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(format!("{test} : {skipped}, et SVAROG_REQUIRE_FFMPEG est posée").into());
    }
    eprintln!("{test} : {skipped}, non joué");
    Ok(None)
}

/// L'environnement du processus, lu comme `main.rs` le lit : avec perte
/// plutôt qu'en paniquant sur une valeur qui n'est pas de l'Unicode.
fn environment() -> std::collections::BTreeMap<String, String> {
    std::env::vars_os()
        .map(|(name, value)| {
            (
                name.to_string_lossy().into_owned(),
                value.to_string_lossy().into_owned(),
            )
        })
        .collect()
}

impl Machine {
    /// Écrit en `path` 3 s de [`BACKGROUND`] à 25 i/s, avec du silence.
    pub fn background(&self, path: &Path) -> Result<(), Box<dyn StdError>> {
        let mut command = self.ffmpeg();
        command.args(["-f", "lavfi", "-i"]);
        command.arg(format!(
            "color=c={BACKGROUND}:size={WIDTH}x{HEIGHT}:rate=25"
        ));
        command.args(["-f", "lavfi", "-i", "anullsrc=r=48000:cl=stereo"]);
        command.args(["-t", "3", "-c:v", "libx264", "-preset", "ultrafast"]);
        command.args(["-pix_fmt", "yuv420p", "-c:a", "aac"]);
        command.arg(path);
        run(command, "fond").map(drop)
    }

    /// La luminance de la trame de `video` à `at` secondes, un octet par
    /// pixel (`rawvideo` en `gray`), lue sur stdout sans fichier.
    pub fn frame(&self, video: &Path, at: &str) -> Result<Vec<u8>, Box<dyn StdError>> {
        let mut command = self.ffmpeg();
        command.args(["-ss", at]).arg("-i").arg(video);
        command.args(["-frames:v", "1", "-f", "rawvideo", "-pix_fmt", "gray", "-"]);
        let frame = run(command, "extraction de trame")?;
        if frame.len() != WIDTH * HEIGHT {
            return Err(format!(
                "{} à {at} s : trame de {} octets, {} attendus",
                video.display(),
                frame.len(),
                WIDTH * HEIGHT
            )
            .into());
        }
        Ok(frame)
    }

    /// ffmpeg, muet hors erreur, sans stdin, qui écrase sa sortie.
    fn ffmpeg(&self) -> Command {
        let mut command = Command::new(self.binaries.ffmpeg());
        command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
        command
    }
}

/// Lance `command` et rend son stdout, ou son stderr en erreur.
fn run(mut command: Command, what: &str) -> Result<Vec<u8>, Box<dyn StdError>> {
    let output = command.stdin(Stdio::null()).output()?;
    if output.status.success() {
        return Ok(output.stdout);
    }
    Err(format!(
        "{what} : ffmpeg {} :\n{}",
        output.status,
        String::from_utf8_lossy(&output.stderr)
    )
    .into())
}
