//! L'épisode type et ses deux montages : à l'ancienne, comme le script des
//! épisodes 3D le faisait avant SV-430, et à la nouvelle.
//!
//! Le même épisode des deux côtés : une image de 8 s, quatre répliques à
//! leurs instants, une musique baissée sous la voix et fondue en sortie,
//! des bruitages, trois titres, un filigrane sur sa piste, des sous-titres
//! incrustés, puis la sauvegarde et la fermeture.

use std::error::Error as StdError;
use std::path::Path;

use serde_json::{Value, json};

use crate::agent::Agent;
use crate::media::Files;

pub mod new;
pub mod old;

/// La cadence du projet.
const FPS: i64 = 25;

/// Les pistes, de bas en haut.
const TRACKS: [(&str, &str); 6] = [
    ("video", "Vidéo"),
    ("text", "Titres"),
    ("text", "Filigrane"),
    ("audio", "Voix"),
    ("audio", "Musique"),
    ("audio", "Bruitages"),
];

/// L'instant de chaque réplique, en trames : ce que l'agent calcule, à
/// l'ancienne, de ses secondes.
const VOICES: [i64; 4] = [12, 50, 88, 126];

/// Les titres : texte, première trame, nombre de trames.
const TITLES: [(&str, i64, i64); 3] = [("UN", 25, 30), ("DEUX", 75, 25), ("TROIS", 150, 38)];

/// Le fondu de sortie de la musique, en trames.
const MUSIC_FADE: i64 = 30;

/// De combien la musique baisse sous la voix, en décibels.
const DUCK_DEPTH: i64 = 9;

/// Les deux mots de chaque réplique, dits sur les onze premières trames
/// de sa voix puis les onze suivantes.
const WORDS: [(&str, &str); 4] = [
    ("Première", "réplique."),
    ("Deuxième", "réplique."),
    ("Troisième", "réplique."),
    ("Quatrième", "réplique."),
];

/// Un nombre de trames en `"num/den"`.
fn frames(count: i64) -> String {
    format!("{count}/{FPS}")
}

/// Le même nombre de trames en secondes décimales, comme l'agent les
/// pense : `12` trames, `"0.48"`.
fn seconds(count: i64) -> String {
    format!("{}.{:02}", count / FPS, count % FPS * 4)
}

/// Un chemin en chaîne.
fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Le style d'un titre, ou du filigrane (`small`).
fn style(small: bool) -> Value {
    json!({
        "font_family": "DejaVu Sans",
        "size_px": if small { 20 } else { 72 },
        "color": "#ffd400ff",
        "align": "center",
        "outline": { "color": "#000000ff", "width_px": if small { 2 } else { 6 } },
    })
}

/// Les sous-titres incrustés, mot à mot, chaque instant écrit par `time`
/// depuis son nombre de trames.
fn subtitles(time: fn(i64) -> String) -> Value {
    let words: Vec<Value> = WORDS
        .iter()
        .zip(VOICES)
        .flat_map(|(&(first, second), at)| {
            [(first, at), (second, at + 11)]
                .map(|(text, at)| json!({ "text": text, "start": time(at), "end": time(at + 11) }))
        })
        .collect();
    let karaoke = json!({ "words_per_group": 3, "accent": "#ffd400ff", "uppercase": true });
    json!({
        "language": "fr", "mode": "burn_in", "words": words,
        "style": {
            "font": "DejaVu Sans", "size": 28, "margin": 120,
            "preset": "episode", "karaoke": karaoke,
        },
    })
}

/// La création d'un titre, sur la piste que `track` désigne.
fn title(track: (&str, &str), content: &str, start: &str, duration: &str) -> Value {
    json!({
        "op": "create", track.0: track.1, "content": content,
        "range": { "start": start, "duration": duration },
        "style": style(false), "anchor": "center",
        "position": { "x": "1/2", "y": "1/5" },
    })
}

/// Le filigrane, sur la piste que `track` désigne, tout l'épisode.
fn watermark(track: (&str, &str), until: &str) -> Value {
    json!({
        "op": "create", track.0: track.1, "content": "@svarog",
        "range": { "start": "0", "duration": until },
        "style": style(true), "anchor": "bottom_right",
        "position": { "x": "17/18", "y": "15/16" },
    })
}

/// Le projet neuf, sous `root`.
fn project(root: &Path, name: &str) -> Value {
    json!({
        "path": written(&root.join(format!("{name}.svarog"))),
        "name": name,
        "frame_rate": "25/1",
        "resolution": { "width": 360, "height": 640 },
    })
}
