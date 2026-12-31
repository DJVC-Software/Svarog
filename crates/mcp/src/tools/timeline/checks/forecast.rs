//! Prévoir le brouillon (SV-463) : avec `checks` et `network`, la réponse
//! porte `forecast`, ce que les posts de l'utilisateur sur ce réseau
//! disent d'un post comme ce montage.
//!
//! **Le serveur n'a pas les posts** : Diffusion, dans la fenêtre, écrit
//! à chaque analyse un fichier de prévision dans le cache
//! (`bench.rs`) ; le serveur y lit, pour le réseau visé, ce que chaque
//! niveau des facteurs que le montage fixe ajoute, en log, à ce qui n'en
//! dépend pas. Il décrit le montage (`draft.rs`), prend le niveau de
//! chaque facteur — ou « inconnu », la moyenne du réseau —, et
//! additionne. La médiane et les « 8 fois sur 10 » sont cette somme plus
//! les déciles des erreurs « un post à la fois » des posts du réseau.
//!
//! **L'ouverture et le créneau prévu** (SV-480) : l'accroche se devine
//! dans l'ouverture et la légende par les règles de Diffusion, sur les
//! accroches que le banc porte (`choose.rs`) ; le créneau prévu
//! (`slot.rs`) prend son niveau, et le levier du créneau part de lui.
//!
//! **Il se tait** plutôt que de deviner : `forecast { silent, posts? }`,
//! `silent` parmi `no_network` (le carré ne vise aucun réseau Buffer),
//! `no_analysis` (aucun fichier : Diffusion n'a pas analysé de posts),
//! `too_few_posts` (moins de 30 posts terminés sur le réseau),
//! `no_model` et `empty_timeline`.

mod bench;
mod choose;
mod draft;
mod slot;

use std::path::Path;

use serde_json::{Map, Value, json};
use svarog_project::ProjectService;
use svarog_timeline::{Network, Timecode};

use crate::error::{ToolError, text};
use crate::tools::time;

use self::bench::{Bench, Knob, Level, Lever};
use self::choose::{Said, chosen, guessed, hook_name};
use super::Aim;

pub(in crate::tools::timeline) use self::slot::{Slot, SlotParams};

/// `forecast` pour `aim` sur le projet ouvert de `service`, lu dans le
/// fichier `file` s'il y en a un.
///
/// # Errors
///
/// `no_project` sans projet ouvert.
pub(super) fn forecast(
    service: &ProjectService,
    aim: &Aim,
    file: Option<&Path>,
) -> Result<Value, ToolError> {
    let Some(buffer) = buffer(aim.network) else {
        return Ok(silent("no_network", None));
    };
    let Some(Ok(found)) = file.map(|file| bench::read(file, buffer)) else {
        return Ok(silent("no_analysis", None));
    };
    let Some(bench) = found else {
        return Ok(silent("too_few_posts", Some(0)));
    };
    if let Some(reason) = &bench.silent {
        return Ok(silent(reason, Some(bench.posts)));
    }
    let draft = draft::draft(service)?;
    if draft.seconds <= 0.0 {
        return Ok(silent("empty_timeline", Some(bench.posts)));
    }
    let said = Said {
        draft: &draft,
        caption: aim.caption.as_deref().unwrap_or_default(),
        slot: aim.slot,
    };
    Ok(told(&bench, &said))
}

/// Le réseau Buffer d'un réseau visé.
const fn buffer(network: Network) -> Option<&'static str> {
    match network {
        Network::TikTok => Some("tiktok"),
        Network::Reels => Some("instagram"),
        Network::Shorts => Some("youtube"),
        Network::Square => None,
    }
}

/// Une prévision qui se tait.
fn silent(reason: &str, posts: Option<usize>) -> Value {
    let mut fields = Map::new();
    fields.insert("silent".to_owned(), json!(reason));
    if let Some(posts) = posts {
        fields.insert("posts".to_owned(), json!(posts));
    }
    Value::Object(fields)
}

/// La prévision de `said` sous `bench`, et ses leviers.
fn told(bench: &Bench, said: &Said<'_>) -> Value {
    let mut centre = bench.base;
    let mut levers = Vec::new();
    for knob in &bench.knobs {
        let Some(level) = chosen(bench, knob, said) else {
            continue;
        };
        centre += level.mean;
        if let Some(lever) = &level.lever {
            levers.push(lever_of(bench, knob, (level, lever), said));
        }
    }
    let [low, middle, high] = bench.spread.map(|share| rounded((centre + share).exp()));
    json!({
        "median": middle,
        "interval": [low, high],
        "posts": bench.posts,
        "explained": rounded(bench.explained),
        "levers": levers,
    })
}

/// Un levier dans la réponse : le facteur, d'où et vers où, l'effet et
/// son intervalle à 80 %, son mot, et l'endroit du montage — le début
/// pour l'ouverture —, ou le créneau à prévoir.
fn lever_of(
    bench: &Bench,
    knob: &Knob,
    (start, lever): (&Level, &Lever),
    said: &Said<'_>,
) -> Value {
    let mut fields = Map::new();
    fields.insert("factor".to_owned(), json!(knob.knob));
    let (from, to) = named(bench, knob.knob.as_str(), (start, lever), said);
    fields.insert("from".to_owned(), json!(from));
    fields.insert("to".to_owned(), json!(to));
    fields.insert("effect".to_owned(), json!(rounded(lever.effect)));
    let interval = [rounded(lever.low), rounded(lever.high)];
    fields.insert("interval".to_owned(), json!(interval));
    fields.insert("word".to_owned(), json!(lever.word));
    let draft = said.draft;
    let (at, tracks, clips) = match knob.knob.as_str() {
        "duration" => (Some(draft.end), &[][..], &[][..]),
        "hook" | "opening_text" | "opening_voice" | "opening_cut" => {
            (Some(Timecode::ZERO), &[][..], &[][..])
        }
        "cuts" => (None, draft.pictures.as_slice(), &[][..]),
        "subtitles" => (None, draft.captions.as_slice(), &[][..]),
        "music" => (None, draft.scores.as_slice(), draft.score_clips.as_slice()),
        _ => (None, &[][..], &[][..]),
    };
    if let Some(at) = at {
        fields.insert("at".to_owned(), time::compact(at));
    }
    if !tracks.is_empty() {
        let ids = tracks.iter().map(|id| text(*id)).collect();
        fields.insert("track_ids".to_owned(), Value::Array(ids));
    }
    if !clips.is_empty() {
        let ids = clips.iter().map(|id| text(*id)).collect();
        fields.insert("clip_ids".to_owned(), Value::Array(ids));
    }
    if let Some(slot) = (knob.knob == "slot").then(|| target(knob, lever)).flatten() {
        fields.insert("slot".to_owned(), slot);
    }
    Value::Object(fields)
}

/// D'où et vers où, dits : une accroche par son nom, « aucune
/// accroche » quand l'ouverture n'en désigne pas.
fn named<'a>(
    bench: &'a Bench,
    knob: &str,
    (start, lever): (&'a Level, &'a Lever),
    said: &Said<'_>,
) -> (Option<&'a str>, &'a str) {
    if knob != "hook" {
        return (start.name.as_deref(), &lever.to);
    }
    let from = guessed(bench, said).map_or("aucune accroche", |id| hook_name(bench, id));
    (Some(from), hook_name(bench, &lever.to))
}

/// Le créneau vers lequel mène `lever`, `{ day, hour }`.
fn target(knob: &Knob, lever: &Lever) -> Option<Value> {
    let goal = (knob.levels.iter()).find(|level| level.name.as_deref() == Some(&lever.to))?;
    slot::written(goal.day?, goal.min?)
}

/// `value` au centième.
fn rounded(value: f64) -> f64 {
    (value * 100.0).round() / 100.0
}
