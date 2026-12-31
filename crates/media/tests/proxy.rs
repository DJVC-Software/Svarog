//! Les proxys des fixtures de `just fixtures` (docs/INGENIERIE.md § 3.5),
//! flux et dimensions vérifiés par le vrai `ffprobe` : 960 × 540 en H.264
//! pour la 4K, l'audio recopié, écrit là où le cache le dit ; le fichier
//! déjà là servi par le cache sans processus ; la piste audio réencodée
//! quand la politique le dit, sur un média que le test génère lui-même ;
//! une source plus petite que la politique gardée à sa hauteur ; et le
//! chemin enregistré dans l'index. Les refus sont dans `proxy_errors.rs`.
//! Les fichiers vont dans un dossier temporaire.
//!
//! Sans `ffmpeg` sur le poste, il n'y a rien à produire et les tests
//! rendent `Ok(())` ; avec `ffmpeg` mais sans fixtures, ils échouent en
//! disant quoi lancer : la CI génère toujours les fixtures avant de tester.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::Duration;

use svarog_media::{
    CacheCategory, CacheKey, DiskCache, FfmpegProxyMaker, FfprobeProber, MediaEntry, MediaIndex,
    ProxyAudio, ProxyMaker, ProxyPolicy,
};
use svarog_timeline::{IdGen, MediaId};

type TestResult = Result<(), Box<dyn StdError>>;

/// Un gibioctet : rien n'est évincé pendant un test.
const CAP: u64 = 1 << 30;

/// Une 720p d'une seconde dont la piste audio est en AC-3 : un encodeur
/// natif de ffmpeg, que MP4 admet tel quel, et l'AAC s'en distingue au
/// codec.
const AC3_720P: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "testsrc=size=1280x720:rate=25:duration=1",
    "-f",
    "lavfi",
    "-i",
    "sine=frequency=440:sample_rate=48000:duration=1",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-pix_fmt",
    "yuv420p",
    "-c:a",
    "ac3",
];

/// Une source de 240 lignes, une seconde, sans son : moins que la
/// politique par défaut.
const TESTSRC_240P: &[&str] = &[
    "-f",
    "lavfi",
    "-i",
    "testsrc=size=320x240:rate=25:duration=1",
    "-c:v",
    "libx264",
    "-preset",
    "veryfast",
    "-pix_fmt",
    "yuv420p",
];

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

// `FIXTURES_DIR` est le réglage de `scripts/fixtures.sh` ; sinon
// `target/fixtures` à la racine du workspace.
fn fixtures_dir() -> PathBuf {
    std::env::var_os("FIXTURES_DIR").map_or_else(
        || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
        PathBuf::from,
    )
}

// Un dossier par test, dans le dossier temporaire du système : aucune
// dépendance de test, et deux tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-media-proxy-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Ce qu'un test a sous la main : l'index d'un média, un cache et un
/// dossier à lui.
struct Bench {
    index: MediaIndex,
    id: MediaId,
    cache: DiskCache,
    root: PathBuf,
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
    Ok(Some(imported(test, &dir.join(fixture))?))
}

/// L'index du média en `path`, sondé par le vrai ffprobe, un cache et un
/// dossier pour `test`.
fn imported(test: &str, path: &Path) -> Result<Bench, Box<dyn StdError>> {
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let mut index = MediaIndex::default();
    let id = index.import(&prober, &mut IdGen::new(), path)?;
    let root = temp_dir(test)?;
    Ok(Bench {
        index,
        id,
        cache: DiskCache::new(root.join("cache"), CAP)?,
        root,
    })
}

impl Bench {
    fn entry(&self) -> Result<&MediaEntry, Box<dyn StdError>> {
        Ok(self
            .index
            .entry(self.id)
            .ok_or("média importé absent de l'index")?)
    }

    /// Le proxy de l'entrée par le cache, écrit par `maker` s'il n'y est
    /// pas : la composition du service d'import.
    fn cached_proxy(&mut self, maker: &FfmpegProxyMaker) -> Result<PathBuf, Box<dyn StdError>> {
        let entry = self.entry()?.clone();
        let key = CacheKey {
            fingerprint: entry.fingerprint,
            category: CacheCategory::Proxy {
                max_height: maker.max_height(),
            },
        };
        Ok(self
            .cache
            .get_or_create(key, |path| maker.write_proxy(&entry, path))?)
    }

    /// Le proxy de l'entrée par `maker`, écrit sous `name` dans le dossier
    /// du test.
    fn proxy_at(&self, maker: &FfmpegProxyMaker, name: &str) -> Result<PathBuf, Box<dyn StdError>> {
        let output = self.root.join(name);
        maker.write_proxy(self.entry()?, &output)?;
        Ok(output)
    }

    fn cleanup(self) -> io::Result<()> {
        fs::remove_dir_all(self.root)
    }
}

/// Écrit `name` dans `dir` avec les arguments `recipe`, par le ffmpeg du
/// `PATH` — pas celui de l'adaptateur.
fn generate(dir: &Path, name: &str, recipe: &[&str]) -> Result<PathBuf, Box<dyn StdError>> {
    let out = dir.join(name);
    let status = process::Command::new("ffmpeg")
        .args(["-hide_banner", "-loglevel", "error", "-y"])
        .args(recipe)
        .arg(&out)
        .status()?;
    if !status.success() {
        return Err(format!("génération de {name} : ffmpeg terminé avec {status}").into());
    }
    Ok(out)
}

fn maker(ffmpeg: &str, policy: ProxyPolicy, timeout: Duration) -> FfmpegProxyMaker {
    FfmpegProxyMaker::new(PathBuf::from(ffmpeg), policy, timeout)
}

/// Une ligne par flux de `path`, par le vrai ffprobe : `codec,largeur,
/// hauteur,format` pour une vidéo, `codec` seul pour une piste audio.
fn probe(path: &Path) -> Result<Vec<String>, Box<dyn StdError>> {
    let output = process::Command::new("ffprobe")
        .args(["-v", "error", "-show_entries"])
        .arg("stream=codec_name,width,height,pix_fmt")
        .args(["-of", "csv=p=0"])
        .arg(path)
        .output()?;
    if !output.status.success() {
        return Err(String::from_utf8_lossy(&output.stderr).into_owned().into());
    }
    Ok(String::from_utf8(output.stdout)?
        .lines()
        .map(|line| line.trim_end_matches(',').to_owned())
        .collect())
}

#[test]
fn the_4k_fixture_gives_a_960_by_540_h264_proxy_with_its_audio_copied_where_the_cache_says()
-> TestResult {
    let Some(mut bench) = bench("4k", "testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    let path = bench.cached_proxy(&maker(
        "ffmpeg",
        ProxyPolicy::default(),
        Duration::from_secs(120),
    ))?;
    let print = bench.entry()?.fingerprint.to_string();
    assert!(path.starts_with(bench.root.join("cache")));
    assert!(
        path.ends_with(Path::new(&print).join("proxy-540.mp4")),
        "{}",
        path.display()
    );
    assert_eq!(probe(&path)?, ["h264,960,540,yuv420p", "aac"]);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_second_request_is_served_by_the_cache_without_launching_ffmpeg() -> TestResult {
    let Some(mut bench) = bench("cached", "testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let path = bench.cached_proxy(&maker(
        "ffmpeg",
        ProxyPolicy::default(),
        Duration::from_secs(120),
    ))?;
    let written = fs::metadata(&path)?.modified()?;
    // Un ffmpeg qui n'existe pas : la seconde demande ne peut réussir que
    // sans le lancer.
    let absent = maker(
        "ffmpeg-absent",
        ProxyPolicy::default(),
        Duration::from_secs(1),
    );
    assert_eq!(bench.cached_proxy(&absent)?, path);
    assert_eq!(
        fs::metadata(&path)?.modified()?,
        written,
        "le fichier n'a pas été réécrit"
    );
    // 720 lignes pour un proxy de 540 : c'est l'appelant qui a jugé,
    // l'adaptateur encode ; et sans piste audio, le proxy n'en a pas non
    // plus.
    assert_eq!(probe(&path)?, ["h264,960,540,yuv420p"]);
    bench.cleanup()?;
    Ok(())
}

#[test]
fn the_aac_policy_reencodes_an_ac3_track_that_copy_keeps_as_is() -> TestResult {
    if !ffmpeg_installed() {
        return Ok(());
    }
    let dir = temp_dir("ac3")?;
    let bench = imported("ac3-copy", &generate(&dir, "ac3-720p.mp4", AC3_720P)?)?;
    let copied = bench.proxy_at(
        &maker("ffmpeg", ProxyPolicy::default(), Duration::from_secs(60)),
        "copy.mp4",
    )?;
    assert_eq!(probe(&copied)?, ["h264,960,540,yuv420p", "ac3"]);
    // La piste audio n'est pas dans la clé du cache : deux politiques
    // audio écriraient au même chemin, d'où deux fichiers nommés ici.
    let aac = ProxyPolicy {
        audio: ProxyAudio::Aac128,
        ..ProxyPolicy::default()
    };
    let encoded = bench.proxy_at(&maker("ffmpeg", aac, Duration::from_secs(60)), "aac.mp4")?;
    assert_eq!(probe(&encoded)?, ["h264,960,540,yuv420p", "aac"]);
    fs::remove_dir_all(dir)?;
    bench.cleanup()?;
    Ok(())
}

#[test]
fn a_source_smaller_than_the_policy_keeps_its_height() -> TestResult {
    if !ffmpeg_installed() {
        return Ok(());
    }
    let dir = temp_dir("240p")?;
    let bench = imported(
        "240p-proxy",
        &generate(&dir, "testsrc-240p-1s.mp4", TESTSRC_240P)?,
    )?;
    let path = bench.proxy_at(
        &maker("ffmpeg", ProxyPolicy::default(), Duration::from_secs(60)),
        "small.mp4",
    )?;
    // 240 lignes, c'est moins que 540 : le proxy n'est pas agrandi, il
    // est réencodé tel quel.
    assert_eq!(probe(&path)?, ["h264,320,240,yuv420p"]);
    fs::remove_dir_all(dir)?;
    bench.cleanup()?;
    Ok(())
}

#[test]
fn set_proxy_records_the_path_on_the_entry_and_a_new_import_keeps_it() -> TestResult {
    let Some(mut bench) = bench("index", "testsrc-4k-5s.mp4")? else {
        return Ok(());
    };
    assert_eq!(bench.entry()?.proxy, None, "rien avant la génération");
    let path = bench.cached_proxy(&maker(
        "ffmpeg",
        ProxyPolicy::default(),
        Duration::from_secs(120),
    ))?;
    bench.index.set_proxy(bench.id, path.clone())?;
    assert_eq!(bench.entry()?.proxy, Some(path.clone()));
    let json = serde_json::to_string(&bench.index)?;
    let read: MediaIndex = serde_json::from_str(&json)?;
    assert_eq!(read, bench.index, "le proxy voyage avec l'index");
    // Réimporter le même contenu ne consomme pas d'identifiant et ne
    // perd pas le proxy : le média n'a pas changé.
    let prober = FfprobeProber::new(PathBuf::from("ffprobe"), Duration::from_secs(30));
    let source = bench.entry()?.path.clone();
    assert_eq!(
        bench.index.import(&prober, &mut IdGen::new(), &source)?,
        bench.id
    );
    assert_eq!(bench.entry()?.proxy, Some(path));
    bench.cleanup()?;
    Ok(())
}
