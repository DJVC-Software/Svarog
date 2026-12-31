//! Le montage à la nouvelle (SV-430, SV-441) : les pistes posées par
//! `project_new` et nommées ensuite, les fichiers posés par leur chemin
//! sans durée, la musique réglée à la pose, les instants en secondes, les
//! titres en un lot.

use super::*;

/// Monte l'épisode à la nouvelle sous `root`.
///
/// # Errors
///
/// Le premier appel refusé.
pub fn mount(agent: &mut Agent, root: &Path, files: &Files) -> Result<(), Box<dyn StdError>> {
    let mut new = project(root, "nouveau");
    let tracks: Vec<Value> = TRACKS
        .iter()
        .map(|(kind, name)| json!({ "kind": kind, "name": name }))
        .collect();
    new["tracks"] = json!(tracks);
    agent.call("project_new", &new)?;
    agent.call(
        "timeline_edit",
        &json!({ "op": "batch", "ops": montage(files) }),
    )?;
    agent.call(
        "text_layer_edit",
        &json!({ "op": "batch", "ops": dressing() }),
    )?;
    agent.call("subtitles_set", &subtitles(seconds))?;
    agent.call("project_save", &json!({}))?;
    agent.call("project_close", &json!({}))?;
    Ok(())
}

/// Le lot des clips : chaque fichier par son chemin, entier, et la musique
/// baissée sous la voix.
fn montage(files: &Files) -> Vec<Value> {
    let place = |file: &Path, track: &str, at: String| {
        let source = json!({ "path": written(file) });
        json!({ "op": "overwrite", "track": track, "at": at, "source": source })
    };
    let mut ops = vec![place(&files.video, "Vidéo", "0".to_owned())];
    for (voice, at) in files.voices.iter().zip(VOICES) {
        ops.push(place(voice, "Voix", seconds(at)));
    }
    let mut music = place(&files.music, "Musique", "0".to_owned());
    music["fade_out"] = json!(seconds(MUSIC_FADE));
    ops.push(music);
    ops.push(place(&files.effects, "Bruitages", "0".to_owned()));
    let duck = json!({ "under_track": "Voix", "depth": DUCK_DEPTH });
    ops.push(json!({ "op": "set_track", "track": "Musique", "duck": duck }));
    ops
}

/// Le lot des calques : les trois titres, au modèle et au placement prêts
/// (SV-423), et le filigrane.
fn dressing() -> Vec<Value> {
    let mut ops: Vec<Value> = TITLES
        .iter()
        .map(|&(content, start, length)| {
            json!({
                "op": "create", "track": "Titres", "content": content,
                "range": { "start": seconds(start), "duration": seconds(length) },
                "preset": "episode", "placement": "upper_third",
                "style": { "font_family": "DejaVu Sans", "size_px": 72, "align": "center" },
            })
        })
        .collect();
    ops.push(watermark(("track", "Filigrane"), "8"));
    ops
}
