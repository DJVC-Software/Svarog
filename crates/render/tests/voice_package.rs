//! Le paquet « Voix nette » (SV-541), lu tel que le dépôt le livre et
//! rendu par un vrai ffmpeg, mesuré au décibel.
//!
//! Une voix de synthèse — des sinus aux harmoniques d'une voix, modulés,
//! qui parlent six dixièmes de chaque seconde — noyée dans un bruit rose.
//! Le niveau se mesure dans les silences, où seul le bruit sonne, et dans
//! la voix. Les effets sont ceux du manifeste de l'exemple, leurs modèles
//! résolus dans son dossier par [`EffectDef::rooted`], comme Svarog le
//! fait à la lecture d'une extension. Aucun réseau : tout est sur place.

// Les mesures se disent au lecteur du journal.
#![allow(clippy::print_stderr)]

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::num::NonZeroU32;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::Duration;

use serde::Deserialize;
use svarog_media::{FfmpegBinaries, FfprobeProber, MediaIndex};
use svarog_render::{Assets, EffectBook, EffectDef, FontIndex, compile};
use svarog_timeline::{
    Clip, EffectToken, EffectValue, ExtensionEffect, FrameRate, IdGen, TimeRange, Timecode,
    Timeline, TimelineSettings, TrackKind,
};

mod common;

use common::{run, temp_dir};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le dossier du paquet, dans les exemples du dépôt.
const PACKAGE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/extensions/voix-nette"
);

/// La voix : un fondamental de 140 Hz en vibrato et ses harmoniques,
/// modulés à 4 Hz, qui sonnent de 0 à 0,6 s de chaque seconde.
const VOICE: &str = "aevalsrc=if(lt(mod(t\\,1)\\,0.6)\\,0.12*(sin(2*PI*140*t+3*sin(2*PI*5*t))\
+0.8*sin(2*PI*280*t+6*sin(2*PI*5*t))+0.6*sin(2*PI*420*t+9*sin(2*PI*5*t))\
+0.5*sin(2*PI*700*t)+0.3*sin(2*PI*1120*t))*(0.6+0.4*sin(2*PI*4*t))\\,0):s=48000";

/// Les silences : de 0,7 à 0,95 s de chaque seconde. Le son hors de la
/// fenêtre est mis à zéro et non retiré : le ffmpeg 8.0.1 d'Ubuntu laisse
/// tout passer par `aselect`, qui mesurait alors le son entier (SV-547).
/// Les zéros baissent du même écart les deux mesures d'une même fenêtre.
const GAPS: &str = "aeval='val(ch)*gte(mod(t\\,1)\\,0.7)*lt(mod(t\\,1)\\,0.95)':c=same";
/// La voix : de 0,1 à 0,5 s de chaque seconde.
const SPOKEN: &str = "aeval='val(ch)*gte(mod(t\\,1)\\,0.1)*lt(mod(t\\,1)\\,0.5)':c=same";

/// Le manifeste, réduit à ses effets.
#[derive(Deserialize)]
struct Manifest {
    effects: Vec<EffectDef>,
}

/// Le livre du paquet, ses fichiers résolus dans son dossier.
fn book() -> Result<EffectBook, Box<dyn StdError>> {
    let text = std::fs::read_to_string(Path::new(PACKAGE).join("extension.toml"))?;
    let manifest: Manifest = toml::from_str(&text)?;
    let rooted = manifest
        .effects
        .into_iter()
        .map(|effect| effect.rooted(Path::new(PACKAGE)))
        .collect::<Result<Vec<_>, _>>()?;
    let mut book = EffectBook::new();
    book.add(&EffectToken::new("voix-nette")?, rooted);
    Ok(book)
}

/// L'effet `effect` du paquet, aux valeurs `values`.
fn applied(
    effect: &str,
    values: &[(&str, EffectValue)],
) -> Result<ExtensionEffect, Box<dyn StdError>> {
    let values = values
        .iter()
        .map(|(name, value)| Ok((EffectToken::new(name)?, value.clone())))
        .collect::<Result<BTreeMap<_, _>, svarog_timeline::TokenError>>()?;
    Ok(ExtensionEffect {
        extension: EffectToken::new("voix-nette")?,
        effect: EffectToken::new(effect)?,
        enabled: true,
        values,
    })
}

/// Écrit quatre secondes de mire, au son `noise` mêlé à la voix.
fn media(binaries: &FfmpegBinaries, dir: &Path, noise: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("voix.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc2=size=160x120:rate=25"]);
    command.args(["-f", "lavfi", "-i", VOICE, "-f", "lavfi", "-i", noise]);
    command.args(["-filter_complex", "[1][2]amix=inputs=2:normalize=0[a]"]);
    command.args(["-map", "0:v", "-map", "[a]", "-t", "4"]);
    command.args(["-c:v", "ffv1", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
    command.arg(&file);
    run(command, "voix bruitée")?;
    Ok(file)
}

/// Le rendu de la voix bruitée de `noise` sous `effects`.
fn rendered(
    binaries: &FfmpegBinaries,
    (dir, name): (&Path, &str),
    noise: &str,
    effects: Vec<ExtensionEffect>,
) -> Result<PathBuf, Box<dyn StdError>> {
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &media(binaries, dir, noise)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (160, 120))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(4, 1)?)?;
    let mut clip = Clip::new(timeline.fresh()?, &media, source, Timecode::ZERO)?;
    clip.extension_effects = effects;
    timeline.add_clip(video, clip)?;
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

/// Le niveau moyen, en dB, du son de `file` que `select` retient.
fn level(binaries: &FfmpegBinaries, file: &Path, select: &str) -> Result<f64, Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats", "-i"]);
    command.arg(file);
    command.args(["-map", "0:a", "-af", &format!("{select},volumedetect")]);
    command.args(["-f", "null", "-"]);
    let measured = command.stdin(Stdio::null()).output()?;
    let report = String::from_utf8_lossy(&measured.stderr).into_owned();
    let value = report
        .split("mean_volume:")
        .nth(1)
        .and_then(|level| level.split_whitespace().next())
        .ok_or_else(|| format!("volumedetect sans mesure :\n{report}"))?;
    Ok(value.parse()?)
}

/// Les niveaux des silences et de la voix, sans puis avec `effect`.
fn measured(
    binaries: &FfmpegBinaries,
    test: &str,
    noise: &str,
    effect: ExtensionEffect,
) -> Result<[f64; 4], Box<dyn StdError>> {
    let dir = temp_dir(test)?;
    let plain = rendered(binaries, (&dir, "nu"), noise, Vec::new())?;
    let cleaned = rendered(binaries, (&dir, "nette"), noise, vec![effect])?;
    let levels = [
        level(binaries, &plain, GAPS)?,
        level(binaries, &cleaned, GAPS)?,
        level(binaries, &plain, SPOKEN)?,
        level(binaries, &cleaned, SPOKEN)?,
    ];
    eprintln!(
        "{test} : bruit {:.1} → {:.1} dB, voix {:.1} → {:.1} dB",
        levels[0], levels[1], levels[2], levels[3]
    );
    Ok(levels)
}

/// Un bruit rose constant, de graine fixe.
const PINK: &str = "anoisesrc=color=pink:amplitude=0.08:seed=7:s=48000";

#[test]
fn the_neural_denoiser_lowers_the_noise_and_keeps_the_voice() -> TestResult {
    let Some(binaries) = common::ffmpeg("débruitage neuronal")? else {
        return Ok(());
    };
    for model in ["parole", "voix", "bruyant"] {
        let chosen = EffectValue::Choice(EffectToken::new(model)?);
        let effect = applied("debruitage", &[("model", chosen)])?;
        let [noisy, cleaned, voice, kept] =
            measured(&binaries, &format!("debruitage-{model}"), PINK, effect)?;
        assert!(
            cleaned < noisy - 6.0,
            "{model} : le bruit baisse de 6 dB au moins"
        );
        assert!(kept > voice - 3.0, "{model} : la voix reste à 3 dB près");
    }
    Ok(())
}

#[test]
fn the_hiss_filter_lowers_a_broadband_noise() -> TestResult {
    let Some(binaries) = common::ffmpeg("souffle")? else {
        return Ok(());
    };
    let effect = applied("souffle", &[])?;
    let [noisy, cleaned, voice, kept] = measured(&binaries, "souffle", PINK, effect)?;
    assert!(cleaned < noisy - 4.0, "le souffle baisse de 4 dB au moins");
    assert!(kept > voice - 3.0, "la voix reste à 3 dB près");
    Ok(())
}

#[test]
fn the_hum_filter_removes_the_mains_and_its_harmonics() -> TestResult {
    let Some(binaries) = common::ffmpeg("bourdonnement")? else {
        return Ok(());
    };
    let hum = "aevalsrc=0.1*sin(2*PI*60*t)+0.05*sin(2*PI*120*t)+0.03*sin(2*PI*180*t):s=48000";
    let mains = EffectValue::Choice(EffectToken::new("amerique")?);
    let effect = applied("bourdonnement", &[("mains", mains)])?;
    let [noisy, cleaned, ..] = measured(&binaries, "bourdonnement", hum, effect)?;
    assert!(
        cleaned < noisy - 15.0,
        "le bourdonnement baisse de 15 dB au moins"
    );
    Ok(())
}

#[test]
fn the_radio_voice_renders_and_keeps_the_voice_audible() -> TestResult {
    let Some(binaries) = common::ffmpeg("voix radio")? else {
        return Ok(());
    };
    let effect = applied("radio", &[("dose", EffectValue::Number(80))])?;
    let [_, _, voice, radio] = measured(&binaries, "radio", PINK, effect)?;
    assert!(
        radio > voice,
        "la voix radio sonne plus fort : {voice:.1} → {radio:.1} dB"
    );
    assert!(radio < -3.0, "sans saturer : {radio:.1} dB");
    Ok(())
}
