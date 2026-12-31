//! Ce que la garde de `seen` compare, sans session ni ffmpeg (SV-273) : la
//! timeline de référence, et la garde appelée comme `timeline_edit`
//! l'appelle, sur l'opération que la frontière a lue. Ce qu'elle refuse
//! d'une écriture entre deux sessions est dans `stale.rs` ; `seen` écrit à
//! l'horloge, dans `seen/clock.rs` ; les membres d'un groupe de liens,
//! dans `seen/linked.rs`.

use std::error::Error as StdError;

use serde_json::{Value, json};
use svarog_timeline::Editor;

use crate::error::ToolError;

use super::super::params::EditParams;
use super::super::stale;
use super::{TestResult, cut, editing, first_clip, page};

mod clock;
mod linked;

/// Le premier refus de l'opération que `arguments` décrit, à la frontière
/// ou à la garde, ou rien si les deux la laissent passer.
fn guarded(editor: &Editor, arguments: Value) -> Result<Result<(), ToolError>, Box<dyn StdError>> {
    let params: EditParams = serde_json::from_value(arguments)?;
    Ok(params
        .op()
        .and_then(|op| stale::check(editor.timeline(), &op)))
}

/// `seen` recopié de l'entrée d'un clip : chaque temps sous le nom
/// `champ` suivi de `suffix` — rien pour `"num/den"`, `_display` pour
/// l'horloge.
fn seen_of(entry: &Value, suffix: &str) -> Value {
    let source = &entry["source"];
    json!({
        "position": entry[format!("position{suffix}")],
        "duration": entry[format!("duration{suffix}")],
        "source": {
            "start": source[format!("start{suffix}")],
            "duration": source[format!("duration{suffix}")],
        },
    })
}

/// `seen` recopié de `page` pour le clip d'entrée `entry` : son entrée, et
/// dans `links` celle de chacun des autres clips qui portent son
/// `link_group_id`, aucun s'il est nul.
pub(super) fn linked_seen(page: &Value, entry: &Value) -> Value {
    let group = &entry["link_group_id"];
    let links: Vec<Value> = page["clips"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|other| !group.is_null() && other["link_group_id"] == *group)
        .filter(|other| other["id"] != entry["id"])
        .map(|other| {
            let mut link = seen_of(other, "");
            link["clip_id"] = other["id"].clone();
            link
        })
        .collect();
    let mut seen = seen_of(entry, "");
    seen["links"] = json!(links);
    seen
}

/// Les trois opérations à écart sur `clip`, chacune avec `seen`.
fn relative(clip: &str, seen: &Value) -> [Value; 3] {
    [
        json!({
            "op": "trim", "clip_id": clip, "edge": "out", "delta": "1/25", "mode": "plain",
            "seen": seen,
        }),
        json!({ "op": "slip", "clip_id": clip, "delta": "1/25", "seen": seen }),
        json!({ "op": "slide", "clip_id": clip, "delta": "1/25", "seen": seen }),
    ]
}

/// Lu tel qu'il est, le clip passe la garde des trois opérations ; une
/// seule des quatre valeurs lue autrement, et chacune est refusée par
/// `stale_clip`, qui nomme le clip et porte son entrée de
/// `timeline_inspect`, sans membre : il n'est pas lié.
#[test]
fn each_of_the_four_values_read_otherwise_refuses_each_relative_op() -> TestResult {
    let (editor, _) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let entry = page(&editor)?["clips"][0].clone();
    for op in relative(&clip, &seen_of(&entry, "")) {
        assert_eq!(guarded(&editor, op)?, Ok(()));
    }
    for field in [
        "/position",
        "/duration",
        "/source/start",
        "/source/duration",
    ] {
        let mut seen = seen_of(&entry, "");
        *seen.pointer_mut(field).ok_or(field)? = json!("7/3");
        for op in relative(&clip, &seen) {
            let Err(refused) = guarded(&editor, op)? else {
                return Err(format!("{field} lu autrement, garde passée").into());
            };
            assert_eq!(refused.code, "stale_clip", "{field}");
            let details = refused.details.ok_or("détails absents")?;
            assert_eq!(details["clip"], json!(clip), "{field}");
            assert_eq!(details["found"], entry, "{field}");
            assert_eq!(details["links"], json!([]), "{field}");
        }
    }
    Ok(())
}

/// `seen` récrit dans une base triple : `"2/1"` devient `"6/3"`, le même
/// instant, que la lecture garde dans sa base sans le réduire.
fn tripled(seen: &Value) -> Result<Value, Box<dyn StdError>> {
    let mut tripled = seen.clone();
    for field in [
        "/position",
        "/duration",
        "/source/start",
        "/source/duration",
    ] {
        let time = tripled.pointer_mut(field).ok_or(field)?;
        let (num, den) = time
            .as_str()
            .and_then(|text| text.split_once('/'))
            .ok_or(field)?;
        *time = json!(format!(
            "{}/{}",
            num.parse::<i64>()? * 3,
            den.parse::<u32>()? * 3
        ));
    }
    Ok(tripled)
}

/// La garde compare des instants, non des écritures : `seen` écrit dans
/// une autre base que celle que `timeline_inspect` rend dit le même clip,
/// et passe.
#[test]
fn a_seen_written_in_another_base_reads_the_same_clip() -> TestResult {
    let (editor, _) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let entry = page(&editor)?["clips"][0].clone();
    let read = seen_of(&entry, "");
    let written = tripled(&read)?;
    assert_ne!(written, read, "deux écritures distinctes");
    for op in relative(&clip, &written) {
        assert_eq!(guarded(&editor, op)?, Ok(()), "{written}");
    }
    Ok(())
}

/// Un temps de `seen` mal écrit, celui du clip ou celui d'un membre, est
/// refusé à la frontière par `invalid_time`, et un membre mal nommé par
/// `invalid_id`, chacun sous le chemin du champ fautif.
#[test]
fn a_seen_value_badly_written_is_refused_under_its_path() -> TestResult {
    let (editor, _) = editing(cut()?)?;
    let clip = serde_json::to_value(first_clip(&editor)?)?.to_string();
    let read = seen_of(&page(&editor)?["clips"][0], "");
    let mut time = read.clone();
    time["source"]["start"] = json!("2.5");
    let mut member = read.clone();
    member["clip_id"] = json!("9");
    member["source"]["start"] = json!("2.5");
    let mut member_time = read.clone();
    member_time["links"] = json!([member]);
    member["clip_id"] = json!("09");
    member["source"]["start"] = read["source"]["start"].clone();
    let mut member_id = read;
    member_id["links"] = json!([member]);
    for (seen, code, path) in [
        (time, "invalid_time", "seen.source.start"),
        (member_time, "invalid_time", "seen.links.source.start"),
        (member_id, "invalid_id", "seen.links.clip_id"),
    ] {
        let slip = json!({ "op": "slip", "clip_id": clip, "delta": "1/25", "seen": seen });
        let Err(refused) = guarded(&editor, slip)? else {
            return Err(format!("{path} mal écrit accepté").into());
        };
        assert_eq!(refused.code, code, "{path}");
        assert_eq!(refused.details, Some(json!({ "parameter": path })));
    }
    Ok(())
}
