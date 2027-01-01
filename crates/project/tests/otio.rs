//! L'export OTIO des fixtures de référence relu par la bibliothèque
//! `OpenTimelineIO` elle-même (SV-116, docs/INGENIERIE.md § 3.5) : chaque
//! fichier passe par `otiostat`, qui l'analyse avec le lecteur C++ de
//! référence — un schéma inconnu, un champ mal typé s'y voient — et
//! vérifie que toutes les pistes ont la même longueur ; puis par
//! `otiotool --verify-ranges`, qui juge la source de chaque clip dans
//! l'intervalle de son média. OTIO n'a pas de `--validate` : ces deux
//! commandes sont ce que sa console offre.
//!
//! Les outils viennent du paquet Python `opentimelineio` (`pipx install
//! opentimelineio` en CI, ou sur ce poste) ; sans eux sur le PATH, les
//! tests le disent sur stderr et rendent `Ok(())`, comme ceux de `media`
//! sans ffmpeg. Aucun des deux ne rend un code d'échec quand l'analyse
//! échoue : c'est leur sortie qui est lue.

// Un export non relu se dit au lecteur du journal de test ; le test
// n'installe aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::{Path, PathBuf};
use std::process::{Command, Output, Stdio};

use std::num::NonZeroU32;

use svarog_project::{Project, ProjectMeta, to_otio};
use svarog_timeline::{
    Clip, FrameRate, Ratio, TimeRange, Timecode, Timeline, TimelineSettings, TrackKind, fixtures,
};

type TestResult = Result<(), Box<dyn StdError>>;

/// Une entrée d'index telle que `media` l'écrit : `clip.mp4`, 10 s,
/// vidéo 25 i/s sans son, l'empreinte du vecteur vide de BLAKE3.
const MEDIA_ENTRY: &str = concat!(
    r#"{"path":"clip.mp4","fingerprint":{"size":3,"#,
    r#""head":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""tail":"af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262","#,
    r#""duration":"10/1"},"info":{"container":"mov,mp4","duration":"10/1","streams":["#,
    r#"{"Video":{"codec":"h264","width":1280,"height":720,"frame_rate":"25/1","#,
    r#""pixel_format":"yuv420p","color":null}}]},"proxy":null,"imported_at":0}"#
);

/// Ce qu'`otiostat` doit dire d'un export : lu par le lecteur de
/// référence, un `Timeline.1`, des pistes de même longueur.
const STAT_LINES: [&str; 3] = [
    "parsed: True",
    "top level object: Timeline.1",
    "Tracks are the same length: True",
];

/// Le projet « Référence » sur `timeline`.
fn project(timeline: Timeline) -> Project {
    let metadata = ProjectMeta {
        name: "Référence".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    Project::new(metadata, timeline)
}

/// `simple_cut` dont le premier clip joue `clip.mp4`, par le fichier :
/// l'index n'a pas d'autre entrée que l'import.
fn with_media() -> Result<Project, Box<dyn StdError>> {
    let json = project(fixtures::simple_cut()?).to_json()?;
    let indexed = json.replacen(
        r#""entries": {}"#,
        &format!(r#""entries": {{"2": {MEDIA_ENTRY}}}"#),
        1,
    );
    assert_ne!(indexed, json);
    Ok(Project::from_json(&indexed)?)
}

/// Un clip qui joue `[8 s, 2 s)` de `clip.mp4` à la moitié de la vitesse —
/// quatre secondes de piste pour deux secondes de média —, et l'index qui
/// porte ce média.
fn retimed() -> Result<Project, Box<dyn StdError>> {
    let time_base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(time_base, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = timeline.fresh()?;
    let slow = Clip {
        id: timeline.fresh()?,
        media,
        source: TimeRange::new(Timecode::new(8, 1)?, Timecode::new(2, 1)?)?,
        position: Timecode::new(0, 1)?,
        speed: Ratio::new(1, 2)?,
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    timeline.add_clip(video, slow)?;
    let json = project(timeline).to_json()?;
    let key = serde_json::to_string(&media)?;
    let indexed = json.replacen(
        r#""entries": {}"#,
        &format!(r#""entries": {{"{key}": {MEDIA_ENTRY}}}"#),
        1,
    );
    assert_ne!(indexed, json);
    Ok(Project::from_json(&indexed)?)
}

/// Un dossier par test, dans le dossier temporaire du système : deux
/// tests ne se marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir =
        std::env::temp_dir().join(format!("svarog-project-otio-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// Lance `tool` avec `args` ; `None` s'il n'est pas sur le PATH, export
/// non relu.
fn run(tool: &str, args: &[&str]) -> io::Result<Option<Output>> {
    let launched = Command::new(tool)
        .args(args)
        // Les noms sortent en UTF-8 quel que soit le codage de la console.
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null())
        .output();
    match launched {
        Ok(output) => Ok(Some(output)),
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            // Comme `SVAROG_REQUIRE_FFMPEG` : le message ci-dessous part dans la
            // sortie que `nextest` n'imprime qu'en échec, donc un poste nu voit
            // un `PASS` muet et le critère d'acceptation n'est prouvé par rien.
            // C'est la variable qui le tient, et `ci.yml` la pose dans le job
            // qui installe l'outil par `pipx`.
            if std::env::var_os("SVAROG_REQUIRE_OTIOTOOL").is_some() {
                let refused =
                    format!("{tool} absent du PATH, et SVAROG_REQUIRE_OTIOTOOL est posée");
                return Err(io::Error::other(refused));
            }
            eprintln!("otio : {tool} absent du PATH, export non relu");
            Ok(None)
        }
        Err(error) => Err(error),
    }
}

/// `otiostat` sur `path` : chaque ligne de [`STAT_LINES`] sur stdout, rien
/// sur stderr — c'est là qu'il rapporte un échec, sans code de sortie.
/// `None` sans l'outil.
fn stat(path: &Path) -> Result<Option<String>, Box<dyn StdError>> {
    let Some(output) = run("otiostat", &[&path.to_string_lossy()])? else {
        return Ok(None);
    };
    let stdout = String::from_utf8(output.stdout)?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        output.status.success() && stderr.trim().is_empty(),
        "otiostat {} : {}\n{stderr}\n{stdout}",
        path.display(),
        output.status
    );
    for line in STAT_LINES {
        assert!(
            stdout.lines().any(|found| found.trim() == line),
            "otiostat {} : « {line} » absent de\n{stdout}",
            path.display()
        );
    }
    Ok(Some(stdout))
}

/// `otiotool --verify-ranges --list-media` sur `path` : la sortie, rien
/// sur stderr. `None` sans l'outil.
fn verify(path: &Path) -> Result<Option<String>, Box<dyn StdError>> {
    let args = [
        "--input",
        &path.to_string_lossy(),
        "--verify-ranges",
        "--list-media",
    ];
    let Some(output) = run("otiotool", &args)? else {
        return Ok(None);
    };
    let stdout = String::from_utf8(output.stdout)?;
    let stderr = String::from_utf8(output.stderr)?;
    assert!(
        output.status.success() && stderr.trim().is_empty(),
        "otiotool {} : {}\n{stderr}\n{stdout}",
        path.display(),
        output.status
    );
    Ok(Some(stdout))
}

/// Écrit l'export de `project` en `<dir>/<name>.otio` et le rend.
fn write(dir: &Path, name: &str, project: &Project) -> Result<PathBuf, Box<dyn StdError>> {
    let path = dir.join(format!("{name}.otio"));
    fs::write(&path, to_otio(project, dir)?)?;
    Ok(path)
}

#[test]
fn every_reference_fixture_is_read_by_otiostat_with_tracks_of_equal_length() -> TestResult {
    let dir = temp_dir("fixtures")?;
    let exports = [
        write(&dir, "simple_cut", &project(fixtures::simple_cut()?))?,
        write(
            &dir,
            "with_transition",
            &project(fixtures::with_transition()?),
        )?,
        write(
            &dir,
            "with_text_layers",
            &project(fixtures::with_text_layers()?),
        )?,
        write(&dir, "multitrack", &project(fixtures::multitrack()?))?,
    ];
    for path in &exports {
        if stat(path)?.is_none() {
            fs::remove_dir_all(&dir)?;
            return Ok(());
        }
        let Some(listing) = verify(path)? else {
            fs::remove_dir_all(&dir)?;
            return Ok(());
        };
        assert!(
            !listing.contains("OUT OF BOUNDS"),
            "{} : {listing}",
            path.display()
        );
    }
    let stats = stat(&exports[3])?.ok_or("otiostat absent")?;
    assert!(stats.contains("number of clips: 5"), "{stats}");
    assert!(stats.contains("number of tracks: 3"), "{stats}");
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// La référence d'un média connu est un fichier par son URL, et la source
/// du clip tient dans sa durée : ce qu'`otiotool` juge « IN BOUNDS ».
#[test]
fn a_known_media_is_a_file_url_whose_clip_is_in_bounds_for_otiotool() -> TestResult {
    let dir = temp_dir("media")?;
    let path = write(&dir, "with_media", &with_media()?)?;
    if stat(&path)?.is_none() {
        fs::remove_dir_all(&dir)?;
        return Ok(());
    }
    let Some(listing) = verify(&path)? else {
        fs::remove_dir_all(&dir)?;
        return Ok(());
    };
    assert!(listing.contains("CLIP: clip IN BOUNDS"), "{listing}");
    assert!(listing.contains("MEDIA: file:///"), "{listing}");
    assert!(listing.contains("/clip.mp4"), "{listing}");
    assert!(!listing.contains("OUT OF BOUNDS"), "{listing}");
    fs::remove_dir_all(&dir)?;
    Ok(())
}

/// La vitesse ne déplace pas la plage écrite : deux secondes de média
/// prises à huit secondes, jouées deux fois moins vite — quatre secondes
/// de piste —, restent `[8 s, 2 s)` dans un média de dix secondes. Écrire
/// la durée occupée sur la piste donnerait `[8 s, 4 s)`, deux secondes
/// au-delà du média, et `otiotool` le dirait « OUT OF BOUNDS ».
#[test]
fn a_retimed_clip_keeps_the_media_range_and_stays_in_bounds_for_otiotool() -> TestResult {
    let dir = temp_dir("retimed")?;
    let path = write(&dir, "retimed", &retimed()?)?;
    let Some(listing) = verify(&path)? else {
        fs::remove_dir_all(&dir)?;
        return Ok(());
    };
    assert!(listing.contains("CLIP: clip IN BOUNDS"), "{listing}");
    assert!(!listing.contains("OUT OF BOUNDS"), "{listing}");
    fs::remove_dir_all(&dir)?;
    Ok(())
}
