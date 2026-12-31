//! Le montage à l'ancienne : un appel par piste, trois par fichier posé
//! (`media_import`, `media_info` pour la durée, `overwrite`), un par titre,
//! les identifiants relus par `timeline_inspect`, chaque instant converti
//! en trames par l'agent. C'est ce que faisait `svarog_projet.py`.

use std::collections::BTreeMap;

use super::*;

/// Les identifiants des pistes, par nom.
type Tracks = BTreeMap<String, String>;

/// Monte l'épisode à l'ancienne sous `root`.
///
/// # Errors
///
/// Le premier appel refusé.
pub fn mount(agent: &mut Agent, root: &Path, files: &Files) -> Result<(), Box<dyn StdError>> {
    agent.call("project_new", &project(root, "ancien"))?;
    for (kind, name) in TRACKS {
        agent.call(
            "timeline_edit",
            &json!({ "op": "add_track", "kind": kind, "name": name }),
        )?;
    }
    let tracks = read_tracks(&agent.call("timeline_inspect", &json!({}))?)?;
    place(agent, &tracks, (&files.video, "Vidéo"), 0)?;
    for (voice, at) in files.voices.iter().zip(VOICES) {
        place(agent, &tracks, (voice, "Voix"), at)?;
    }
    let music = place(agent, &tracks, (&files.music, "Musique"), 0)?;
    place(agent, &tracks, (&files.effects, "Bruitages"), 0)?;
    let duck = json!({ "under": tracks["Voix"], "depth": DUCK_DEPTH });
    let set = json!({ "op": "set_track", "track_id": tracks["Musique"], "duck": duck });
    agent.call("timeline_edit", &set)?;
    let fade = json!({ "op": "set_clip", "clip_id": music, "fade_out": frames(MUSIC_FADE) });
    agent.call("timeline_edit", &fade)?;
    dress(agent, &tracks)?;
    agent.call("project_save", &json!({}))?;
    agent.call("project_close", &json!({}))?;
    Ok(())
}

/// Les titres, les sous-titres et le filigrane, un appel chacun.
fn dress(agent: &mut Agent, tracks: &Tracks) -> Result<(), Box<dyn StdError>> {
    let titles = ("track_id", tracks["Titres"].as_str());
    for (content, start, length) in TITLES {
        let create = title(titles, content, &frames(start), &frames(length));
        agent.call("text_layer_edit", &create)?;
    }
    agent.call("subtitles_set", &subtitles(frames))?;
    let mark = ("track_id", tracks["Filigrane"].as_str());
    agent.call("text_layer_edit", &watermark(mark, &frames(8 * FPS)))?;
    Ok(())
}

/// Les identifiants des pistes que `page` liste, par nom.
fn read_tracks(page: &Value) -> Result<Tracks, Box<dyn StdError>> {
    let listed = page["tracks"].as_array().ok_or("pistes absentes")?;
    let pairs = listed.iter().map(|track| {
        let name = track["name"].as_str().ok_or("nom absent")?;
        let id = track["track_id"].as_str().ok_or("identifiant absent")?;
        Ok((name.to_owned(), id.to_owned()))
    });
    pairs.collect::<Result<Tracks, Box<dyn StdError>>>()
}

/// Importe `file`, lit sa durée, et le pose en entier sur la piste `track`
/// à la trame `at` ; rend l'identifiant du clip posé.
fn place(
    agent: &mut Agent,
    tracks: &Tracks,
    (file, track): (&Path, &str),
    at: i64,
) -> Result<Value, Box<dyn StdError>> {
    let imported = agent.call("media_import", &json!({ "path": written(file) }))?;
    let media = imported["media_id"].clone();
    let info = agent.call("media_info", &json!({ "media_id": media }))?;
    let whole = whole_frames(info["info"]["duration"].as_str().ok_or("durée absente")?)?;
    let source = json!({ "media_id": media, "start": "0/1", "duration": frames(whole) });
    let op =
        json!({ "op": "overwrite", "track_id": tracks[track], "at": frames(at), "source": source });
    let done = agent.call("timeline_edit", &op)?;
    Ok(done["created_clip_ids"][0].clone())
}

/// Les trames entières d'une durée `"num/den"`, arrondies vers le bas :
/// le calcul que l'agent faisait lui-même.
fn whole_frames(duration: &str) -> Result<i64, Box<dyn StdError>> {
    let (num, den) = duration.split_once('/').ok_or("durée hors « num/den »")?;
    Ok(num.parse::<i64>()? * FPS / den.parse::<i64>()?)
}
