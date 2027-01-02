//! Les effets d'extension (SV-510), rendus par un vrai ffmpeg et lus au
//! pixel et au décibel.
//!
//! Une mire `testsrc2` de 320 × 240 et un son qui ne sonne que ses deux
//! premiers dixièmes de seconde : un grain d'extension doit changer la
//! trame, un écho doit faire sonner le silence qui suit. Le même effet
//! éteint, ou nommé par une extension que le livre ignore, ne change
//! rien : la trame est celle du clip nu, octet pour octet. Un clip à écho
//! garde sa longueur : le clip qui le suit sonne à son heure (SV-548).

// Les mesures se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde_json::json;
use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{Assets, EffectBook, EffectDef, FontIndex, compile};
use svarog_timeline::{
    Clip, EffectToken, EffectValue, ExtensionEffect, FrameRate, IdGen, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// La trame lue : au milieu de la seconde.
const FRAME: usize = 12;

/// Le livre de l'extension « retro » : un grain et un écho.
fn book() -> Result<EffectBook, Box<dyn StdError>> {
    let grain: EffectDef = serde_json::from_value(json!({
        "id": "grain", "title": "Grain", "kind": "video",
        "params": [{"name": "amount", "title": "Force", "type": "number",
                    "min": 0, "max": 100, "default": 30}],
        "filters": [{"name": "noise", "options": {"alls": "{amount}", "allf": "t"}}],
    }))?;
    let echo: EffectDef = serde_json::from_value(json!({
        "id": "echo", "title": "Écho", "kind": "audio",
        "params": [{"name": "decay", "title": "Retour", "type": "number",
                    "min": 0, "max": 90, "default": 60, "scale": 100}],
        "filters": [{"name": "aecho", "options": {
            "in_gain": "1", "out_gain": "1", "delays": "500", "decays": "{decay}"}}],
    }))?;
    let mut book = EffectBook::new();
    book.add(&EffectToken::new("retro")?, [grain, echo]);
    Ok(book)
}

/// L'effet `effect` de l'extension `extension`, `amount` pour le grain.
fn applied(
    extension: &str,
    effect: &str,
    enabled: bool,
) -> Result<ExtensionEffect, Box<dyn StdError>> {
    let values = BTreeMap::from([(EffectToken::new("amount")?, EffectValue::Number(60))]);
    Ok(ExtensionEffect {
        extension: EffectToken::new(extension)?,
        effect: EffectToken::new(effect)?,
        enabled,
        values: if effect == "grain" {
            values
        } else {
            BTreeMap::new()
        },
    })
}

/// Écrit deux secondes de mire, au son bref, dans `dir`.
fn media(binaries: &FfmpegBinaries, dir: &Path) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("mire.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc2=size=320x240:rate=25"]);
    command.args(["-f", "lavfi", "-i"]);
    command.arg("aevalsrc=if(lt(t\\,0.2)\\,0.5*sin(2*PI*440*t)\\,0):s=48000");
    command.args([
        "-t",
        "2",
        "-c:v",
        "ffv1",
        "-pix_fmt",
        "yuv420p",
        "-c:a",
        "pcm_s16le",
    ]);
    command.arg(&file);
    run(command, "mire")?;
    Ok(file)
}

/// Le rendu sans perte de la mire sous `effects`.
fn rendered(
    binaries: &FfmpegBinaries,
    dir: &Path,
    name: &str,
    effects: Vec<ExtensionEffect>,
) -> Result<PathBuf, Box<dyn StdError>> {
    rendered_clips(binaries, (dir, name), vec![effects])
}

/// Le rendu sans perte de clips bout à bout, chacun la première seconde
/// de la mire sous ses effets, le `n`-ième à la `n`-ième seconde.
fn rendered_clips(
    binaries: &FfmpegBinaries,
    (dir, name): (&Path, &str),
    clips: Vec<Vec<ExtensionEffect>>,
) -> Result<PathBuf, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &media(binaries, dir)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (320, 240))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    for (at, effects) in (0_i64..).zip(clips) {
        let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::new(at, 1)?)?;
        clip.extension_effects = effects;
        timeline.add_clip(video, clip)?;
    }
    let (fonts, effects) = (FontIndex::default(), book()?);
    let assets = Assets {
        media: &index,
        fonts: &fonts,
        effects: &effects,
    };
    let graph = compile(&timeline, assets, None, None)?;
    graph.validate()?;
    common::render_lossless(binaries, &graph, dir, name)
}

/// La trame `FRAME` de `file`, en gris.
fn frame(binaries: &FfmpegBinaries, file: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-i"]);
    command.arg(file);
    command.args(["-vf", &format!("select=eq(n\\,{FRAME}),format=gray")]);
    command.args([
        "-frames:v",
        "1",
        "-fps_mode",
        "passthrough",
        "-f",
        "rawvideo",
        "-",
    ]);
    let read = command.stdin(Stdio::null()).output()?;
    if !read.status.success() || read.stdout.is_empty() {
        return Err(format!("trame : {}", String::from_utf8_lossy(&read.stderr)).into());
    }
    Ok(read.stdout)
}

/// Le niveau moyen, en dB, de `[0,6 s, 0,8 s)` du son de `file` : après
/// le son bref, là où seul un écho sonne.
fn tail_level(binaries: &FfmpegBinaries, file: &Path) -> Result<f64, Box<dyn StdError>> {
    level(binaries, file, (0.6, 0.8))
}

/// Le niveau moyen, en dB, du son de `file` dans `[start, end)`. Le son
/// hors de la fenêtre est mis à zéro : `aselect` laisse tout passer dans
/// le ffmpeg 8.0.1 d'Ubuntu (SV-547).
fn level(
    binaries: &FfmpegBinaries,
    file: &Path,
    (start, end): (f64, f64),
) -> Result<f64, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats", "-i"]);
    command.arg(file);
    let window = format!("aeval='val(ch)*gte(t\\,{start})*lt(t\\,{end})':c=same,volumedetect");
    command.args(["-map", "0:a", "-af", &window, "-f", "null", "-"]);
    let measured = command.stdin(Stdio::null()).output()?;
    let report = String::from_utf8_lossy(&measured.stderr).into_owned();
    let value = report
        .split("mean_volume:")
        .nth(1)
        .and_then(|level| level.split_whitespace().next())
        .ok_or_else(|| format!("volumedetect sans mesure :\n{report}"))?;
    Ok(value.parse()?)
}

/// La part des pixels qui diffèrent entre deux trames de même taille.
fn changed(a: &[u8], b: &[u8]) -> f64 {
    let differ = a.iter().zip(b).filter(|(x, y)| x != y).count();
    f64::from(u32::try_from(differ).unwrap_or(u32::MAX))
        / f64::from(u32::try_from(a.len()).unwrap_or(1))
}

#[test]
fn an_extension_grain_changes_the_picture() -> TestResult {
    let Some(binaries) = common::ffmpeg("grain d'extension")? else {
        return Ok(());
    };
    let dir = temp_dir("extension-grain")?;
    let plain = frame(&binaries, &rendered(&binaries, &dir, "nu", Vec::new())?)?;
    let grain = vec![applied("retro", "grain", true)?];
    let grained = frame(&binaries, &rendered(&binaries, &dir, "grain", grain)?)?;
    let part = changed(&plain, &grained);
    eprintln!("grain : {:.1} % des pixels changés", part * 100.0);
    assert!(part > 0.5, "le grain change la trame : {part:.3}");
    Ok(())
}

#[test]
fn an_effect_turned_off_or_from_a_missing_extension_leaves_the_picture_alone() -> TestResult {
    let Some(binaries) = common::ffmpeg("effet éteint ou manquant")? else {
        return Ok(());
    };
    let dir = temp_dir("extension-absente")?;
    let plain = frame(&binaries, &rendered(&binaries, &dir, "nu", Vec::new())?)?;
    let ignored = vec![
        applied("retro", "grain", false)?,
        applied("absente", "grain", true)?,
    ];
    let kept = frame(&binaries, &rendered(&binaries, &dir, "ignores", ignored)?)?;
    assert!(plain == kept, "la trame est celle du clip nu");
    Ok(())
}

#[test]
fn an_extension_echo_sounds_after_the_sound_has_stopped() -> TestResult {
    let Some(binaries) = common::ffmpeg("écho d'extension")? else {
        return Ok(());
    };
    let dir = temp_dir("extension-echo")?;
    let plain = tail_level(&binaries, &rendered(&binaries, &dir, "nu", Vec::new())?)?;
    let echo = vec![applied("retro", "echo", true)?];
    let echoed = tail_level(&binaries, &rendered(&binaries, &dir, "echo", echo)?)?;
    eprintln!("écho : {plain:.1} dB sans, {echoed:.1} dB avec");
    assert!(plain < -80.0, "sans écho, le silence : {plain:.1} dB");
    assert!(echoed > -40.0, "l'écho sonne : {echoed:.1} dB");
    Ok(())
}

#[test]
fn an_echoed_clip_keeps_its_length_and_the_next_clip_sounds_on_time() -> TestResult {
    let Some(binaries) = common::ffmpeg("longueur d'un clip à écho")? else {
        return Ok(());
    };
    let dir = temp_dir("extension-longueur")?;
    let echo = vec![applied("retro", "echo", true)?];
    let file = rendered_clips(&binaries, (&dir, "deux"), vec![echo, Vec::new()])?;
    // Le second clip sonne de 1 à 1,2 s ; la queue de 500 ms de l'écho du
    // premier, mise bout à bout, le décalait à 1,5 s.
    let on_time = level(&binaries, &file, (1.02, 1.18))?;
    let late = level(&binaries, &file, (1.52, 1.68))?;
    eprintln!("second clip : {on_time:.1} dB à son heure, {late:.1} dB 500 ms après");
    assert!(on_time > -30.0, "le second clip sonne à son heure");
    assert!(late < -80.0, "et pas 500 ms plus tard");
    Ok(())
}
