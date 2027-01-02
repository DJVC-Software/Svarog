//! Ce que les épreuves du paquet « Studio son » (SV-548) partagent : le
//! livre lu dans le manifeste du dépôt, un clip de trois secondes au son
//! de synthèse rendu par le vrai compilateur, et les mesures au décibel.

// Chaque fichier d'épreuves compile ce module entier et n'en appelle
// qu'une part : ce qui sert à l'autre est mort ici.
#![allow(dead_code)]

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

use crate::common::{self, run, temp_dir};

/// Le dossier du paquet, dans les exemples du dépôt.
const PACKAGE: &str = concat!(
    env!("CARGO_MANIFEST_DIR"),
    "/../../examples/extensions/studio-son"
);

/// La durée du clip, en secondes.
pub const SECONDS: i64 = 3;

/// Une voix de synthèse — un fondamental de 140 Hz en vibrato et ses
/// harmoniques, modulés à 4 Hz — qui parle la première seconde, puis se
/// tait : ce qui sonne ensuite vient de l'effet.
pub const VOICE: &str = "aevalsrc=if(lt(t\\,1)\\,0.12*(sin(2*PI*140*t+3*sin(2*PI*5*t))\
+0.8*sin(2*PI*280*t+6*sin(2*PI*5*t))+0.6*sin(2*PI*420*t+9*sin(2*PI*5*t))\
+0.5*sin(2*PI*700*t)+0.3*sin(2*PI*1120*t))*(0.6+0.4*sin(2*PI*4*t))\\,0):s=48000";

/// Un sinus pur de 1 kHz, tout du long.
pub const SINE: &str = "aevalsrc=0.3*sin(2*PI*1000*t):s=48000";

/// Un bruit blanc de graine fixe : toutes les fréquences à la fois.
pub const WHITE: &str = "anoisesrc=color=white:amplitude=0.2:seed=3:s=48000";

/// Le manifeste, réduit à ses effets.
#[derive(Deserialize)]
struct Manifest {
    effects: Vec<EffectDef>,
}

/// Le livre du paquet, lu et jugé comme au chargement d'une extension.
fn book() -> Result<EffectBook, Box<dyn StdError>> {
    let text = std::fs::read_to_string(Path::new(PACKAGE).join("extension.toml"))?;
    let manifest: Manifest = toml::from_str(&text)?;
    let mut book = EffectBook::new();
    book.add(&EffectToken::new("studio-son")?, manifest.effects);
    Ok(book)
}

/// Un réglage : un nombre, ou l'identifiant d'un choix.
pub enum Set<'a> {
    /// Un paramètre `number`.
    Number(&'a str, i32),
    /// Un paramètre `choice`.
    Choice(&'a str, &'a str),
}

/// L'effet `effect` du paquet, réglé par `values`, les autres à leur défaut.
pub fn applied(effect: &str, values: &[Set]) -> Result<ExtensionEffect, Box<dyn StdError>> {
    let mut set = BTreeMap::new();
    for value in values {
        let (name, value) = match value {
            Set::Number(name, number) => (name, EffectValue::Number(*number)),
            Set::Choice(name, id) => (name, EffectValue::Choice(EffectToken::new(id)?)),
        };
        set.insert(EffectToken::new(name)?, value);
    }
    Ok(ExtensionEffect {
        extension: EffectToken::new("studio-son")?,
        effect: EffectToken::new(effect)?,
        enabled: true,
        values: set,
    })
}

/// Écrit `SECONDS` secondes de mire au son `sound` dans `dir`.
fn media(binaries: &FfmpegBinaries, dir: &Path, sound: &str) -> Result<PathBuf, Box<dyn StdError>> {
    let file = dir.join("source.mkv");
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    command.args(["-f", "lavfi", "-i", "testsrc2=size=160x120:rate=25"]);
    command.args(["-f", "lavfi", "-i", sound, "-t", &SECONDS.to_string()]);
    command.args(["-c:v", "ffv1", "-pix_fmt", "yuv420p", "-c:a", "pcm_s16le"]);
    command.arg(&file);
    run(command, "source")?;
    Ok(file)
}

/// Le rendu sans perte d'un clip au son `sound` sous `effects`, dans un
/// dossier à lui nommé `name`.
pub fn rendered(
    binaries: &FfmpegBinaries,
    name: &str,
    sound: &str,
    effects: Vec<ExtensionEffect>,
) -> Result<PathBuf, Box<dyn StdError>> {
    let dir = temp_dir(&format!("studio-son-{name}"))?;
    let prober = FfprobeProber::new(binaries.ffprobe().to_path_buf(), Duration::from_secs(30));
    let (mut index, mut ids) = (MediaIndex::default(), IdGen::new());
    let media = index.import(&prober, &mut ids, &media(binaries, &dir, sound)?)?;
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (160, 120))?;
    let mut timeline = Timeline::new(settings);
    let video = timeline.add_track(TrackKind::Video, "V1")?;
    let media = index.media_ref(media).ok_or("média absent")?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(SECONDS, 1)?)?;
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
    common::render_lossless(binaries, &graph, &dir, "rendu")
}

/// Le son de `[start, end)`, mis à zéro ailleurs : `aselect` laisse tout
/// passer dans le ffmpeg 8.0.1 d'Ubuntu (SV-547).
pub fn window(start: f64, end: f64) -> String {
    format!("aeval='val(ch)*gte(t\\,{start})*lt(t\\,{end})':c=same")
}

/// Ce que `volumedetect` dit du son de `file` passé par `chain` : le
/// niveau moyen en dB, et le nombre d'échantillons.
pub fn detected(
    binaries: &FfmpegBinaries,
    file: &Path,
    chain: &str,
) -> Result<(f64, u64), Box<dyn StdError>> {
    let mut command = Command::new(binaries.ffmpeg());
    command.args(["-hide_banner", "-nostdin", "-v", "info", "-nostats", "-i"]);
    command.arg(file);
    command.args(["-map", "0:a", "-af", &format!("{chain},volumedetect")]);
    command.args(["-f", "null", "-"]);
    let measured = command.stdin(Stdio::null()).output()?;
    let report = String::from_utf8_lossy(&measured.stderr).into_owned();
    // Une première instance du graphe, jamais nourrie, dit ses zéros
    // avant la vraie : la dernière mesure est la bonne.
    let field = |name: &str| {
        report
            .rsplit(name)
            .next()
            .and_then(|rest| rest.split_whitespace().next())
            .map(str::to_owned)
            .ok_or_else(|| format!("volumedetect sans {name}\n{report}"))
    };
    Ok((
        field("mean_volume:")?.parse()?,
        field("n_samples:")?.parse()?,
    ))
}

/// Le niveau moyen, en dB, du son de `file` passé par `chain`.
pub fn level(
    binaries: &FfmpegBinaries,
    file: &Path,
    chain: &str,
) -> Result<f64, Box<dyn StdError>> {
    Ok(detected(binaries, file, chain)?.0)
}
