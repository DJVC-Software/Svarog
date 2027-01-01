//! Un fichier passé par la bibliothèque de référence se relit : critère 3 de
//! SV-117.
//!
//! `otiotool --input <notre export> --output tiers.otio` fait écrire le fichier
//! par `opentimelineio` lui-même, et c'est le producteur tiers le plus dur à
//! récuser — notre propre montage, réécrit par le lecteur que Resolve, Kdenlive
//! et Premiere embarquent. Mesuré avant l'implémentation (obstacle 4) : 0.18.1
//! rend `Clip.2` au lieu de `Clip.1`, une **carte** `media_references` plus
//! `active_media_reference_key` au lieu de `media_reference`, **tous** les
//! `RationalTime` en flottants (`"rate": 25.0, "value": 50.0`), plus `color` sur
//! Clip/Track/Stack/Gap, `available_image_bounds` sur les références et
//! `enabled` sur `LinearTimeWarp.1`. `--downgrade OTIO_CORE:0.14.0` rend bien
//! `Clip.1` mais écrit toujours des flottants.
//!
//! Sans ce critère, un `RationalTime { rate: u32 }` refuserait le premier
//! instant d'un tel fichier — mesuré, « invalid type: floating point `25.0`,
//! expected u32 » — sans que rien ne le dise.
//!
//! Ce qui se compare est `tracks()` au `PartialEq` du domaine. Le ré-export au
//! caractère près n'a pas de sens ici : le fichier relu n'est plus le nôtre.
//! Aucun montage de ce fichier n'a d'index de médias — l'aller-retour sur une
//! `ExternalReference.1` se joue dans les épreuves unitaires, qui tiennent le
//! double du port sans disque.
//!
//! L'outil vient du paquet Python `opentimelineio` ; sans lui sur le PATH, les
//! tests le disent sur stderr et rendent `Ok(())`, comme ceux de `tests/otio.rs`
//! — et ce message-là n'est **pas** bruyant, `nextest` ne l'imprimant qu'en
//! échec. C'est [`REQUIRE`] qui tient le critère, non lui.

// Un fichier non relu se dit au lecteur du journal de test ; le test n'installe
// aucun abonné `tracing`, stderr est ce qu'il a.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use svarog_project::{
    Anywhere, MediaResolver, OtioDeps, Project, ProjectMeta, Unresolved, from_otio, to_otio,
};
use svarog_timeline::{
    Clip, FrameRate, Marker, MarkerColor, MediaId, Ratio, TimeRange, Timecode, Timeline,
    TimelineSettings, TrackKind, Transition, TransitionKind, fixtures,
};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'instant de l'import et la version du logiciel, que l'appelant donne : le
/// format n'en porte aucun.
const IMPORTED_AT: u64 = 1_700_000_000;

/// La version du logiciel qui importe.
const APP_VERSION: &str = "0.0.0";

/// La variable qui rend l'absence de l'outil **bruyante**, sur le modèle de
/// `SVAROG_REQUIRE_FFMPEG` (`crates/render/tests/common/mod.rs`).
///
/// Sans elle, un poste sans `opentimelineio` voit ces deux épreuves rendre
/// `Ok(())` : `nextest` capture stderr et ne l'imprime qu'en échec, le profil
/// `ci` ne pose pas `success-output`, donc le lecteur voit un `PASS` muet et le
/// critère 3 du ticket n'est prouvé par rien. `ci.yml` la pose dans le job qui
/// installe l'outil par `pipx` ; `just test` ne la pose pas, la barrière
/// n'exigeant pas cet outil par ailleurs.
const REQUIRE: &str = "SVAROG_REQUIRE_OTIOTOOL";

/// Le port de résolution, en double : aucun montage d'ici n'a d'index de
/// médias, donc aucun clip ne nomme d'URL et le port ne doit pas être appelé.
/// Les chemins reçus sont gardés pour que l'épreuve puisse le dire.
#[derive(Debug, Default)]
struct Asked {
    calls: Vec<PathBuf>,
}

impl MediaResolver for Asked {
    fn resolve(&mut self, path: &Path) -> Result<MediaId, Unresolved> {
        self.calls.push(path.to_path_buf());
        Err(Unresolved::Missing)
    }
}

/// Le projet « Référence » sur `timeline`.
fn project(timeline: Timeline) -> Project {
    let metadata = ProjectMeta {
        name: "Référence".to_owned(),
        created_at: IMPORTED_AT,
        modified_at: IMPORTED_AT,
        app_version: APP_VERSION.to_owned(),
    };
    Project::new(metadata, timeline)
}

/// Un montage portant ce que la fixture du critère laisse mort : un trou de
/// tête, un trou de queue, une transition, une vitesse, un clip derrière elle,
/// un marqueur noté.
///
/// C'est lui qui fait écrire à la bibliothèque un `Gap.1`, un `Transition.1`
/// avec ses deux décalages, un `LinearTimeWarp.1` et un `Marker.2`. Le clip
/// derrière le clip rapide est ce qui rend la règle de position observable : la
/// bibliothèque, elle, le placerait à 3 s en accumulant les durées écrites, là
/// où l'emprise du clip le met à 2 s (obstacle 7).
fn rich() -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let opening = tile(&mut timeline, 0, 0, 2)?;
    timeline.add_clip(video, opening)?;
    let closing = tile(&mut timeline, 2, 1, 3)?;
    timeline.add_clip(video, closing)?;
    let fade = Transition {
        kind: TransitionKind::CrossFade,
        duration: Timecode::new(1, 2)?,
    };
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(Timecode::new(2, 1)?, fade)?;
    let second = timeline.add_track(TrackKind::Video, "V2")?;
    let mut fast = tile(&mut timeline, 1, 0, 2)?;
    fast.speed = Ratio::new(2, 1)?;
    timeline.add_clip(second, fast)?;
    let behind = tile(&mut timeline, 2, 0, 1)?;
    timeline.add_clip(second, behind)?;
    let id = timeline.fresh()?;
    timeline.markers_mut().insert(Marker {
        id,
        at: Timecode::new(3, 1)?,
        label: "Relire".to_owned(),
        color: MarkerColor::Cyan,
        note: Some("voix à refaire".to_owned()),
    })?;
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Un clip de `seconds` secondes de source prises à `from`, posé à `at`.
fn tile(
    timeline: &mut Timeline,
    at: i64,
    from: i64,
    seconds: i64,
) -> Result<Clip, Box<dyn StdError>> {
    Ok(Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(Timecode::new(from, 1)?, Timecode::new(seconds, 1)?)?,
        position: Timecode::new(at, 1)?,
        speed: Ratio::default(),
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
    })
}

/// Un dossier par test, dans le dossier temporaire du système : deux tests ne se
/// marchent pas dessus.
fn temp_dir(name: &str) -> io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!(
        "svarog-project-tiers-{}-{name}",
        std::process::id()
    ));
    fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// `otiotool --input ours.otio --output tiers.otio` dans `dir` : le texte que la
/// bibliothèque écrit, `None` si l'outil n'est pas sur le PATH.
fn rewritten(dir: &Path, ours: &Path) -> Result<Option<String>, Box<dyn StdError>> {
    let tiers = dir.join("tiers.otio");
    let launched = Command::new("otiotool")
        .args(["--input", &ours.to_string_lossy()])
        .args(["--output", &tiers.to_string_lossy()])
        // Les noms sortent en UTF-8 quel que soit le codage de la console.
        .env("PYTHONIOENCODING", "utf-8")
        .env("PYTHONUTF8", "1")
        .stdin(Stdio::null())
        .output();
    let output = match launched {
        Ok(output) => output,
        Err(error) if error.kind() == io::ErrorKind::NotFound => {
            if std::env::var_os(REQUIRE).is_some() {
                return Err(format!("otiotool absent du PATH, et {REQUIRE} est posée").into());
            }
            eprintln!("otio : otiotool absent du PATH, fichier tiers non produit");
            return Ok(None);
        }
        Err(error) => return Err(Box::new(error)),
    };
    assert!(
        output.status.success(),
        "otiotool {} : {}\n{}",
        ours.display(),
        output.status,
        String::from_utf8_lossy(&output.stderr)
    );
    Ok(Some(fs::read_to_string(&tiers)?))
}

/// Ce que la bibliothèque a changé au texte, relevé dans cette exécution : sans
/// ces trois marques le fichier « tiers » serait le nôtre, et l'épreuve serait
/// creuse. Les trois sont celles de l'obstacle 4, recopiées à la main.
fn bears_the_library_plume(text: &str, name: &str) {
    for mark in [
        r#""OTIO_SCHEMA": "Clip.2""#,
        r#""rate": 25.0"#,
        r#""active_media_reference_key""#,
    ] {
        assert!(
            text.contains(mark),
            "{name} : {mark} absent du fichier tiers"
        );
    }
}

/// La timeline du montage `name`, exportée dans un dossier à elle, réécrite par
/// la bibliothèque de référence, puis relue par l'import ; `None` sans l'outil.
fn round_trip(
    name: &str,
    timeline: Timeline,
) -> Result<Option<(Timeline, Timeline)>, Box<dyn StdError>> {
    let dir = temp_dir(name)?;
    let source = project(timeline);
    let ours = dir.join("ours.otio");
    fs::write(&ours, to_otio(&source, &dir)?)?;
    let Some(text) = rewritten(&dir, &ours)? else {
        fs::remove_dir_all(&dir)?;
        return Ok(None);
    };
    bears_the_library_plume(&text, name);
    let mut resolver = Asked::default();
    let report = from_otio(
        &text,
        OtioDeps {
            otio_dir: &dir,
            bounds: &Anywhere,
            media: &mut resolver,
            defaults: None,
            imported_at: IMPORTED_AT,
            app_version: APP_VERSION,
        },
    )?;
    assert_eq!(
        resolver.calls,
        Vec::<PathBuf>::new(),
        "{name} : port appelé"
    );
    fs::remove_dir_all(&dir)?;
    Ok(Some((source.timeline, report.project.timeline)))
}

/// L'export de la fixture du critère, réécrit par la bibliothèque, se relit et
/// rend les mêmes pistes.
///
/// Les deux repères sur le texte tiers sont relevés dans cette exécution : ce
/// sont eux qui disent que le fichier relu n'est plus le nôtre.
///
/// Tombe sur : un `rate` ou un `value` typé en entier, un dispatch qui ne
/// connaît que `Clip.1`, un `deny_unknown_fields` sur un schéma OTIO.
#[test]
fn a_multitrack_export_rewritten_by_otiotool_still_reads_back() -> TestResult {
    let Some((before, after)) = round_trip("multitrack", fixtures::multitrack()?)? else {
        return Ok(());
    };
    assert_eq!(after.tracks(), before.tracks());
    assert_eq!(after.tracks().len(), 3);
    Ok(())
}

/// Le montage riche, réécrit par la bibliothèque, se relit aussi : c'est lui qui
/// fait passer un trou, une transition, une vitesse et un marqueur par la plume
/// de `opentimelineio`.
///
/// Tombe sur : une transition dont les décalages ne se relisent qu'en entiers,
/// un `LinearTimeWarp.1` refusé pour son `enabled`, une teinte de marqueur que
/// la bibliothèque réécrit autrement, un trou dont la place se prend sur son
/// `start_time` réécrit.
#[test]
fn a_rich_export_rewritten_by_otiotool_still_reads_back() -> TestResult {
    let Some((before, after)) = round_trip("rich", rich()?)? else {
        return Ok(());
    };
    assert_eq!(after.tracks(), before.tracks());
    assert_eq!(after.markers(), before.markers());
    assert_eq!(after.tracks().len(), 2);
    assert_eq!(after.markers().iter().count(), 1);
    Ok(())
}
