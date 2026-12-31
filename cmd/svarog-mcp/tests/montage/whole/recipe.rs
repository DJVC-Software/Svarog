//! Les appels de la recette `docs/mcp/episode.md`, écrits comme elle les
//! écrit : mêmes champs, mêmes instants. Seuls changent les chemins, sous
//! le dossier de l'épreuve, et la police, la première que le poste connaît
//! (`FAMILIES`).

use std::path::Path;

use serde_json::{Value, json};

use super::fixtures::Episode;

/// Les quatre répliques : leur instant sur la piste, tiré des durées des
/// voix synthétisées et donc pas toujours sur une trame (la troisième),
/// et leur texte, connu puisqu'il a été synthétisé.
pub const LINES: [(&str, &str); 4] = [
    ("0.48", "Première réplique."),
    ("2", "Deuxième réplique."),
    ("3.517", "Troisième réplique."),
    ("5.04", "Quatrième réplique."),
];

/// Un chemin en chaîne.
pub fn written(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// Étape 1 : le projet vertical et ses pistes, dans un dossier qui
/// n'existe pas encore ; la piste du rendu 3D marquée synthétique.
pub fn project(root: &Path) -> Value {
    let mut tracks = [
        ("video", "Vidéo"),
        ("text", "Titres"),
        ("text", "Filigrane"),
        ("audio", "Voix"),
        ("audio", "Musique"),
        ("audio", "Bruitages"),
    ]
    .map(|(kind, name)| json!({ "kind": kind, "name": name }));
    tracks[0]["synthetic"] = json!(true);
    json!({
        "path": written(&root.join("montage").join("episode.svarog")), "name": "Épisode",
        "frame_rate": "25/1", "resolution": { "width": 1080, "height": 1920 },
        "tracks": tracks,
    })
}

/// Étape 2 : le rendu posé et coupé en ses deux plans, leur transition,
/// les voix sur la trame, la musique fondue, réglée et baissée sous la
/// voix.
pub fn montage(episode: &Episode) -> Value {
    let mut ops = vec![
        json!({ "op": "overwrite", "track": "Vidéo", "at": "0",
                "source": { "path": written(&episode.render) } }),
        json!({ "op": "split", "track": "Vidéo", "at": ["4"] }),
        json!({ "op": "set_transition", "track": "Vidéo", "at": "4",
                "kind": "zoom_in", "duration": "0.4" }),
    ];
    for (voice, (at, _)) in episode.voices.iter().zip(LINES) {
        let source = json!({ "path": written(voice) });
        ops.push(
            json!({ "op": "overwrite", "track": "Voix", "at": at, "snap": "frame",
                         "source": source }),
        );
    }
    ops.push(json!({
        "op": "overwrite", "track": "Musique", "at": "0",
        "source": { "path": written(&episode.music), "start": "0.25", "duration": "8" },
        "fade_in": "0.5", "fade_out": "1.2",
    }));
    ops.push(json!({ "op": "set_track", "track": "Musique", "volume": 80,
                     "duck": { "under_track": "Voix" } }));
    json!({ "op": "batch", "ops": ops })
}

/// Étape 3 : les bruitages calés sur les temps, les punchs, le
/// tremblement et la pulsation, sur les clips que l'étape 2 a rendus —
/// `clips` est son `created_clip_ids` : plans, voix, musique.
pub fn accents(clips: &[Value]) -> Value {
    let (first, second, music) = (&clips[0], &clips[1], &clips[6]);
    json!({ "op": "batch", "ops": [
        { "op": "add_sfx", "name": "impact", "at": "3.93", "snap": "beat" },
        { "op": "add_sfx", "name": "pop", "at": "6.1", "snap": "beat", "gain_db": -3 },
        { "op": "set_clip", "clip_id": first,
          "motion": { "punch": [{ "at": "0.48" }, { "at": "2" }] } },
        { "op": "set_clip", "clip_id": second, "motion": {
            "punch": [{ "at": "5.04", "strength": 18 }],
            "shake": [{ "at": "4", "duration": "0.5" }],
            "pulse": { "at": "bars", "music_clip_id": music } } },
    ]})
}

/// Étape 4 : les gros titres, en « pop » sur l'étiquette jaune du modèle
/// `badge`, calés sur la musique, et le filigrane.
pub fn titles(font: &str) -> Value {
    let style = json!({ "font_family": font, "size_px": 120, "align": "center" });
    let mut ops: Vec<Value> = [
        ("UN", "1.9", "bar"),
        ("DEUX", "4.1", "bar"),
        ("TROIS", "6.1", "beat"),
    ]
    .map(|(content, start, snap)| {
        json!({
            "op": "create", "track": "Titres", "content": content,
            "range": { "start": start, "duration": "1.2" }, "snap": snap,
            "preset": "badge", "placement": "upper_third",
            "style": style, "entrance": { "kind": "pop" },
        })
    })
    .into();
    ops.push(json!({
        "op": "create", "track": "Filigrane", "content": "@chaine",
        "range": { "start": "0", "duration": "8" }, "placement": "bottom",
        "style": { "font_family": font, "size_px": 40, "color": "#ffffffb3",
                   "align": "center", "outline": { "color": "#000000ff", "width_px": 3 } },
    }));
    json!({ "op": "batch", "ops": ops })
}

/// Le style des sous-titres mot à mot, le mot dit surligné.
fn karaoke(font: &str) -> Value {
    json!({
        "font": font, "size": 78, "margin": 575, "preset": "episode",
        "karaoke": { "words_per_group": 3, "accent": "#ffd400ff", "scale_percent": 113,
                     "entrance": "pop", "uppercase": true, "word_pop": true,
                     "max_width_percent": 80 },
    })
}

/// Étape 5 : les sous-titres, du temps de chaque mot de la piste « Voix »,
/// alignés sur le texte connu de chaque réplique.
pub fn subtitles(font: &str) -> Value {
    let texts: Vec<&str> = LINES.iter().map(|(_, text)| *text).collect();
    json!({
        "language": "fr", "mode": "burn_in",
        "words": { "from_track": "Voix", "texts": texts }, "style": karaoke(font),
    })
}

/// Étape 5 sur un serveur qui ne transcrit pas : les mots donnés, chacun
/// avec son intervalle.
pub fn given_words(words: &[Value], font: &str) -> Value {
    json!({ "language": "fr", "mode": "burn_in", "words": words, "style": karaoke(font) })
}

/// Étape 9 : l'export vertical, sous-titres incrustés.
pub fn render(output: &Path) -> Value {
    json!({ "output": written(output), "preset": "tiktok", "subtitle_language": "fr" })
}
