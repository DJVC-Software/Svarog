//! Le critère de SV-434 : un épisode monté entièrement dans Svarog, de la
//! suite d'images à l'export, en rejouant la recette `docs/mcp/episode.md`
//! contre le binaire, sur des médias lavfi (`whole/fixtures.rs`).
//!
//! L'épreuve compte les appels et compare leur suite à celle que la
//! recette annonce ([`STEPS`]), dont elle vérifie aussi le total écrit
//! dans la recette : l'une ne peut changer sans l'autre. Puis ffprobe lit
//! le fichier exporté — durée, 1080 × 1920, un flux de son.
//!
//! Depuis SV-474, la recette passe par les chemins du premier vrai
//! épisode, et l'épreuve les tient : le dossier du projet créé, le rendu
//! coupé par `split` à une liste, une voix hors trame posée par
//! `snap: "frame"` (l'écart rendu), `set_track` à deux champs et le
//! ducking par défaut sans `music_not_ducked`, la piste du rendu marquée
//! synthétique que `ai_label` signale.
//!
//! Depuis SV-476, les bruitages se posent par leur nom (`add_sfx`), tirés
//! de la bibliothèque que le binaire génère dans les données de
//! l'épreuve, au lieu de fichiers faits à part.
//!
//! Le binaire de la CI est construit sans whisper : l'étape des
//! sous-titres y est refusée par `no_transcriber`, et l'épreuve joue
//! alors l'autre voie de la recette, les mots donnés, comme l'agent le
//! ferait. Les deux voies sont comptées.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::process::Command;
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use svarog_media::FfmpegBinaries;
use svarog_render::FontIndex;

use crate::agent::Agent;
use crate::client::TestResult;

mod fixtures;
mod mastered;
mod recipe;

/// Les appels de la recette, dans l'ordre, un seul `render_status`.
const STEPS: [&str; 12] = [
    "project_new",
    "timeline_edit",
    "timeline_edit",
    "text_layer_edit",
    "subtitles_set",
    "audio_edit",
    "timeline_inspect",
    "preview",
    "project_save",
    "render_start",
    "render_status",
    "project_close",
];

/// Les polices des titres, la première que le poste connaît : celles de
/// `tests/text_layer/machine.rs`.
const FAMILIES: [&str; 3] = ["Arial", "DejaVu Sans", "Liberation Sans"];

/// Le pas entre deux `render_status`, et le temps laissé au rendu.
const POLL: Duration = Duration::from_millis(500);
const RENDER_DEADLINE: Duration = Duration::from_mins(5);

#[test]
fn a_whole_episode_is_mounted_and_exported_by_the_recipe() -> TestResult {
    let Some(binaries) = crate::media::ffmpeg("episode entier")? else {
        return Ok(());
    };
    let fonts = FontIndex::detect();
    let font = FAMILIES
        .into_iter()
        .find(|family| fonts.resolve(family).is_some())
        .ok_or("aucune police de FAMILIES sur ce poste : les titres ne se rendraient pas")?;
    let dir = super::test_dir("sv434")?;
    let episode = fixtures::make(&binaries, &dir)?;
    let mut agent = Agent::start_apart(&dir)?;
    let fell_back = mount(&mut agent, (&dir, font), &episode)?;
    let output = dir.join("episode.mp4");
    finish(&mut agent, &dir, &output)?;
    let log = agent.log.clone();
    agent.end()?;
    assert_eq!(recipe_steps(&log, fell_back), STEPS, "{log:?}");
    assert_announced()?;
    let probed = probe(&binaries, &output)?;
    assert_eq!(probed.size, (1080, 1920), "{probed:?}");
    assert!((7.9..8.2).contains(&probed.seconds), "{probed:?}");
    assert!(probed.audio, "aucun flux de son : {probed:?}");
    assert!(dir.join("vignette.png").is_file(), "vignette absente");
    mastered::assert_mastered(&binaries, &output)?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Les étapes 1 à 5 : rend vrai si les sous-titres ont pris la voie des
/// mots donnés.
fn mount(
    agent: &mut Agent,
    (dir, font): (&Path, &str),
    episode: &fixtures::Episode,
) -> Result<bool, Box<dyn StdError>> {
    agent.call("project_new", &recipe::project(dir))?;
    let placed = agent.call("timeline_edit", &recipe::montage(episode))?;
    let clips = placed["created_clip_ids"]
        .as_array()
        .ok_or("clips absents")?;
    assert_eq!(clips.len(), 7, "{placed}");
    assert_rounded(&placed)?;
    let accents = agent.call("timeline_edit", &recipe::accents(clips))?;
    assert_snapped(&accents, &["4", "6"])?;
    let titles = agent.call("text_layer_edit", &recipe::titles(font))?;
    assert_snapped(&titles, &["2", "4", "6"])?;
    match agent.attempt("subtitles_set", &recipe::subtitles(font))? {
        Ok(_) => Ok(false),
        Err(refused) => {
            let code = refused["code"].as_str().unwrap_or_default();
            assert!(
                ["no_transcriber", "model_missing"].contains(&code),
                "{refused}"
            );
            agent.call("subtitles_set", &recipe::given_words(&given_words(), font))?;
            Ok(true)
        }
    }
}

/// Les étapes 6 à 12 : le master, le contrôle du mix, la vignette, la
/// sauvegarde, l'export suivi jusqu'au bout, la fermeture.
fn finish(agent: &mut Agent, dir: &Path, output: &Path) -> TestResult {
    mastered::master_and_checks(agent)?;
    let thumbnail = recipe::written(&dir.join("vignette.png"));
    let frame = json!({ "op": "frame", "at": "2.5", "output": thumbnail,
        "subtitle_language": "fr" });
    agent.call("preview", &frame)?;
    agent.call("project_save", &json!({}))?;
    let started = agent.call("render_start", &recipe::render(output))?;
    let id = started["render_id"].clone();
    let deadline = Instant::now() + RENDER_DEADLINE;
    loop {
        let page = agent.call("render_status", &json!({ "render_id": id }))?;
        let render = &page["renders"][0];
        match render["status"].as_str() {
            Some("done") => break,
            Some("queued" | "running") if Instant::now() < deadline => thread::sleep(POLL),
            _ => return Err(format!("rendu {id} : {render}").into()),
        }
    }
    agent.call("project_close", &json!({}))?;
    Ok(())
}

/// Les voix posées sur la trame : seule la troisième, à 3,517 s, a bougé,
/// de 0,003 s.
fn assert_rounded(answer: &Value) -> TestResult {
    let snapped = answer["snapped"].as_array().ok_or("snapped absent")?;
    let offsets: Vec<Value> = snapped
        .iter()
        .map(|entry| json!([entry["index"], entry["max_offset"]]))
        .collect();
    let wanted = [
        json!([3, "0"]),
        json!([4, "0"]),
        json!([5, "0.003"]),
        json!([6, "0"]),
    ];
    assert_eq!(offsets, wanted, "{answer}");
    Ok(())
}

/// Les instants où les positions aimantées d'un lot sont tombées.
fn assert_snapped(answer: &Value, wanted: &[&str]) -> TestResult {
    let snapped = answer["snapped"].as_array().ok_or("snapped absent")?;
    let landed: Vec<&str> = snapped.iter().filter_map(|s| s["at"].as_str()).collect();
    assert_eq!(landed, wanted, "{answer}");
    Ok(())
}

/// Les mots de chaque réplique, dits sur ses 0,44 premières secondes
/// puis les 0,44 suivantes : la voie des mots donnés.
fn given_words() -> Vec<Value> {
    let millis = |at: &str| -> u32 {
        let (whole, part) = at.split_once('.').unwrap_or((at, "0"));
        let part = format!("{part:0<3}");
        whole.parse::<u32>().unwrap_or(0) * 1000 + part[..3].parse::<u32>().unwrap_or(0)
    };
    let shown = |ms: u32| format!("{}.{:03}", ms / 1000, ms % 1000);
    recipe::LINES
        .iter()
        .flat_map(|(at, text)| {
            let start = millis(at);
            let mut words = text.split(' ');
            let first = words.next().unwrap_or_default();
            let second = words.next().unwrap_or_default();
            [(first, start), (second, start + 440)].map(|(word, from)| {
                json!({ "text": word, "start": shown(from), "end": shown(from + 440) })
            })
        })
        .collect()
}

/// La suite des appels ramenée à la recette : les relances de
/// `render_status` comptées une fois, et le refus des sous-titres retiré
/// quand l'agent a pris la voie des mots donnés.
fn recipe_steps(log: &[String], fell_back: bool) -> Vec<&str> {
    let mut steps: Vec<&str> = Vec::new();
    for name in log {
        let repeated = steps.last() == Some(&name.as_str());
        if repeated && (name == "render_status" || (fell_back && name == "subtitles_set")) {
            continue;
        }
        steps.push(name);
    }
    steps
}

/// La recette annonce le même total que [`STEPS`].
fn assert_announced() -> TestResult {
    let doc = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../docs/mcp/episode.md");
    let text = fs::read_to_string(&doc)?;
    let announced = format!("**{} appels**", STEPS.len());
    assert!(
        text.contains(&announced),
        "{} n'annonce pas {announced}",
        doc.display()
    );
    Ok(())
}

/// Ce que ffprobe lit du fichier exporté.
#[derive(Debug)]
struct Probed {
    /// Largeur et hauteur de l'image.
    size: (u64, u64),
    /// Durée, en secondes.
    seconds: f64,
    /// Un flux de son est-il là ?
    audio: bool,
}

/// Ce que ffprobe lit du fichier `output`.
fn probe(binaries: &FfmpegBinaries, output: &Path) -> Result<Probed, Box<dyn StdError>> {
    let read = Command::new(binaries.ffprobe())
        .args([
            "-v",
            "error",
            "-of",
            "json",
            "-show_format",
            "-show_streams",
        ])
        .arg(output)
        .output()?;
    let probed: Value = serde_json::from_slice(&read.stdout)?;
    let streams = probed["streams"].as_array().ok_or("flux absents")?;
    let video = streams
        .iter()
        .find(|s| s["codec_type"] == json!("video"))
        .ok_or("aucun flux d'image")?;
    let size = (
        video["width"].as_u64().unwrap_or(0),
        video["height"].as_u64().unwrap_or(0),
    );
    let seconds = probed["format"]["duration"]
        .as_str()
        .and_then(|d| d.parse::<f64>().ok())
        .unwrap_or(0.0);
    let audio = streams.iter().any(|s| s["codec_type"] == json!("audio"));
    Ok(Probed {
        size,
        seconds,
        audio,
    })
}
