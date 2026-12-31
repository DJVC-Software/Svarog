//! Les vignettes des fixtures de `just fixtures` (docs/INGENIERIE.md
//! § 3.5), dimensions et codec vérifiés par le vrai `ffprobe` — pas par le
//! [`Prober`](svarog_media::Prober) du crate, qui refuse une image sans
//! durée — et contenu comparé à la trame que [`FfmpegFrameSource`] rend au
//! même instant : 320 × 180 pour la 1080p, 1280 × 180 pour une bande de
//! quatre, écrites au chemin que le test donne. Le cache et le format sont
//! dans `thumbnails_cache.rs`, les refus dans `thumbnails_errors.rs`. Les
//! fichiers vont dans un dossier temporaire.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::NonZeroU8;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    FfmpegFrameSource, FfmpegThumbnailer, FfprobeProber, FrameSize, FrameSource, MediaEntry,
    MediaIndex, ThumbnailFormat, Thumbnailer,
};
use svarog_timeline::{IdGen, MediaId, Timecode};

type TestResult = Result<(), Box<dyn StdError>>;

/// Une image telle que ffprobe la voit : codec, largeur, hauteur.
type Probed = (String, u32, u32);

/// Tolérance par canal entre une vignette et la trame brute du même
/// instant : l'aller-retour WebP avec perte (ou PNG, sans) sur le dégradé
/// défilant du motif `testsrc`, qui avance de dix à onze niveaux par trame
/// — une image à un instant éloigné est hors tolérance, la voisine non.
///
/// L'écart de la perte dépend de la version de libwebp : 7 au plus ici
/// (Fedora, ffmpeg 9.0.3), 9 sur le runner macOS (Homebrew, ffmpeg 9.1),
/// où la borne de 8 tombait sur une case pourtant juste (SV-509). À 16,
/// deux trames d'écart, vingt niveaux et plus, restent hors tolérance.
const TOLERANCE: u8 = 16;

// Oracle indépendant de l'adaptateur : le système résout `ffmpeg` sur le
// `PATH`, ou ne le trouve pas.
fn ffmpeg_installed() -> bool {
    process::Command::new("ffmpeg")
        .arg("-version")
        .stdout(process::Stdio::null())
        .stderr(process::Stdio::null())
        .status()
        .is_ok()
}

// Second oracle : `ffmpeg -encoders` liste-t-il `libwebp` ? Lu comme un
// texte, sans le parseur du crate.
fn webp_encoder_installed() -> Result<bool, io::Error> {
    let output = process::Command::new("ffmpeg")
        .args(["-hide_banner", "-encoders"])
        .output()?;
    Ok(String::from_utf8_lossy(&output.stdout)
        .lines()
        .any(|line| line.split_whitespace().nth(1) == Some("libwebp")))
}

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

/// Ce qu'un test a sous la main : l'index d'une fixture, le générateur,
/// le format qu'il écrit, un dossier de sortie à lui.
struct Bench {
    index: MediaIndex,
    id: MediaId,
    thumbnailer: FfmpegThumbnailer,
    format: ThumbnailFormat,
    out: PathBuf,
}

/// `None` : pas de ffmpeg sur ce poste, rien à produire.
fn bench(test: &str, fixture: &str) -> Result<Option<Bench>, Box<dyn StdError>> {
    if !ffmpeg_installed() {
        return Ok(None);
    }
    let dir = fixtures_dir();
    if !dir.join("corrupt.mp4").is_file() {
        return Err(format!(
            "fixtures absentes de {} : lancer `just fixtures`",
            dir.display()
        )
        .into());
    }
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), &dir.join(fixture))?;
    let format = if webp_encoder_installed()? {
        ThumbnailFormat::WebP
    } else {
        ThumbnailFormat::Png
    };
    Ok(Some(Bench {
        index,
        id,
        thumbnailer: FfmpegThumbnailer::new(
            PathBuf::from("ffmpeg"),
            format,
            Duration::from_secs(60),
        ),
        format,
        out: temp_dir(test)?,
    }))
}

impl Bench {
    fn entry(&self) -> Result<&MediaEntry, Box<dyn StdError>> {
        Ok(self
            .index
            .entry(self.id)
            .ok_or("média importé absent de l'index")?)
    }

    /// `<name>.<extension>` dans le dossier du test, l'extension étant
    /// celle du format du banc.
    fn output(&self, name: &str) -> PathBuf {
        self.out.join(format!("{name}.{}", self.format.extension()))
    }

    /// Codec attendu dans la sortie de ffprobe pour le format du banc.
    fn codec(&self) -> &'static str {
        match self.format {
            ThumbnailFormat::WebP => "webp",
            ThumbnailFormat::Png => "png",
        }
    }

    /// La trame brute de la fixture à `t`, aux dimensions d'une vignette.
    fn frame_at(&self, t: Timecode) -> Result<Vec<u8>, Box<dyn StdError>> {
        let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
        let source =
            FfmpegFrameSource::new(PathBuf::from("ffmpeg"), prober, Duration::from_secs(30));
        let frame = source.frame_at(&self.entry()?.path, t, FrameSize::Thumbnail)?;
        Ok(frame.data.to_vec())
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.out)
    }
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-media-thumb-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

fn count(n: u8) -> Result<NonZeroU8, String> {
    NonZeroU8::new(n).ok_or_else(|| "compte nul".to_owned())
}

/// Codec, largeur et hauteur de l'image en `path`, par le vrai ffprobe.
fn probe(path: &Path) -> Result<Probed, Box<dyn StdError>> {
    let output = process::Command::new("ffprobe")
        .args([
            "-v",
            "error",
            "-show_entries",
            "stream=codec_name,width,height",
        ])
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()?;
    let text = String::from_utf8(output.stdout)?;
    let [codec, width, height] = text.trim().split(',').collect::<Vec<_>>()[..] else {
        return Err(format!("sortie de ffprobe inattendue : {text:?}").into());
    };
    Ok((codec.to_owned(), width.parse()?, height.parse()?))
}

/// L'image en `path` décodée en RGBA, par le vrai ffmpeg.
fn decode(path: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let output = process::Command::new("ffmpeg")
        .args(["-v", "error", "-i"])
        .arg(path)
        .args(["-f", "rawvideo", "-pix_fmt", "rgba", "pipe:1"])
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(output.stdout)
}

fn pixel(data: &[u8], width: u32, x: u32, y: u32) -> Result<[u8; 4], Box<dyn StdError>> {
    let offset = usize::try_from((y * width + x) * 4)?;
    Ok(<[u8; 4]>::try_from(&data[offset..offset + 4])?)
}

fn assert_colour(actual: [u8; 4], expected: [u8; 4]) {
    let close = actual
        .iter()
        .zip(expected)
        .all(|(a, e)| a.abs_diff(e) <= TOLERANCE);
    assert!(
        close,
        "couleur {actual:?}, attendu {expected:?} à ±{TOLERANCE} par canal"
    );
}

#[test]
fn the_1080p_fixture_gives_a_320_by_180_thumbnail_of_the_image_at_one_second() -> TestResult {
    let Some(bench) = bench("thumb", "testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    let path = bench.output("thumb");
    bench.thumbnailer.write_thumbnail(bench.entry()?, &path)?;
    assert_eq!(probe(&path)?, (bench.codec().to_owned(), 320, 180));
    // 10 % de 10 s : la trame à 1 s. Le dégradé défilant du motif, en
    // (160, 141), dit l'instant ; une couleur unie ne le dirait pas.
    let expected = bench.frame_at(Timecode::new(1, 1)?)?;
    let decoded = decode(&path)?;
    assert_colour(
        pixel(&decoded, 320, 160, 141)?,
        pixel(&expected, 320, 160, 141)?,
    );
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_strip_of_four_of_the_1080p_fixture_is_1280_by_180_in_time_order() -> TestResult {
    let Some(bench) = bench("strip", "testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    let path = bench.output("strip-4");
    bench
        .thumbnailer
        .write_strip(bench.entry()?, count(4)?, &path)?;
    assert_eq!(probe(&path)?, (bench.codec().to_owned(), 1280, 180));
    // Quatre intervalles de 2,5 s : les cases sont les images à 1,25 s,
    // 3,75 s, 6,25 s et 8,75 s, de gauche à droite.
    let decoded = decode(&path)?;
    for (cell, quarters) in [5, 15, 25, 35].into_iter().enumerate() {
        let expected = bench.frame_at(Timecode::new(quarters, 4)?)?;
        let x = 160 + 320 * u32::try_from(cell)?;
        assert_colour(
            pixel(&decoded, 1280, x, 141)?,
            pixel(&expected, 320, 160, 141)?,
        );
    }
    bench.cleanup()?;
    Ok(())
}
