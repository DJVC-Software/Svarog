//! Un écart calculé sur un état périmé (SV-273), par deux sessions HTTP du
//! même binaire : A lit le clip, B le rogne, et le rognage que A avait
//! calculé, dit avec ce qu'il a lu (`seen`), est refusé sans rien écrire.

use std::fs;
use std::path::Path;

use serde_json::{Value, json};

use crate::served::{Served, site};
use crate::session::Session;
use crate::sharing::{fixture, project_new};
use crate::{Outcome, TestResult};

/// Le projet neuf de `a` sous `root`, le média `media` importé, une piste
/// son et, dessus, la source de 2 s à 6 s posée en zéro ; rend le clip.
fn placed(a: &mut Session, root: &Path, media: &Path) -> Outcome<Value> {
    project_new(a, root)?;
    let imported = json!({ "path": media.to_string_lossy() });
    let media_id = a.done("media_import", &imported)?["media_id"].clone();
    let track = json!({ "op": "add_track", "kind": "audio", "name": "A1" });
    let track = a.done("timeline_edit", &track)?["created_track_ids"][0].clone();
    let source = json!({ "media_id": media_id, "start": "2/1", "duration": "4/1" });
    let insert = json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source });
    Ok(a.done("timeline_edit", &insert)?["created_clip_ids"][0].clone())
}

/// La page que `session` lit, et l'entrée du clip `clip` sur elle.
fn read(session: &mut Session, clip: &Value) -> Outcome<(Value, Value)> {
    let page = session.done("timeline_inspect", &json!({}))?;
    let entry = page["clips"]
        .as_array()
        .and_then(|clips| clips.iter().find(|entry| entry["id"] == *clip))
        .cloned()
        .ok_or_else(|| format!("clip {clip} absent : {page}"))?;
    Ok((page, entry))
}

/// Le rognage de la sortie de `clip` de `delta`, avec `seen` recopié de
/// `entry` s'il est donné.
fn trim(clip: &Value, delta: &str, entry: Option<&Value>) -> Value {
    let mut trim = json!({
        "op": "trim", "clip_id": clip, "edge": "out", "delta": delta, "mode": "plain",
    });
    if let Some(entry) = entry {
        let source = &entry["source"];
        trim["seen"] = json!({
            "position": entry["position"], "duration": entry["duration"],
            "source": { "start": source["start"], "duration": source["duration"] },
        });
    }
    trim
}

/// Le critère en serveur partagé. Le rang reste à trois — l'ajout de piste,
/// la pose, le rognage de B —, rien n'est à refaire, le clip relu est celui
/// que B a laissé, fini en 3 s, et le même rognage, relu puis redit, passe
/// et le finit en 4 s.
#[test]
fn a_trim_computed_before_another_session_trimmed_is_refused_and_writes_nothing() -> TestResult {
    let root = site("perime")?;
    let Some(media) = fixture(&root)? else {
        return Ok(());
    };
    let served = Served::start(&root, &[])?;
    let (mut a, mut b) = (served.session()?, served.session()?);
    let clip = placed(&mut a, &root, &media)?;
    let (_, by_a) = read(&mut a, &clip)?;
    b.done("timeline_edit", &trim(&clip, "-1/1", None))?;
    let (_, left_by_b) = read(&mut b, &clip)?;

    let refused = a.call("timeline_edit", &trim(&clip, "1/1", Some(&by_a)))?;
    assert_eq!(refused["isError"], json!(true), "{refused}");
    assert_eq!(
        refused["structuredContent"]["code"], "stale_clip",
        "{refused}"
    );
    let (page, after) = read(&mut a, &clip)?;
    assert_eq!(page["history_position"], 3, "{page}");
    assert_eq!(page["redo_position"], 0, "{page}");
    assert_eq!(page["next_redo"], json!(null), "{page}");
    assert_eq!(after, left_by_b);
    assert_eq!(after["end_display"], "00:00:03.000", "{after}");

    a.done("timeline_edit", &trim(&clip, "1/1", Some(&after)))?;
    let (_, after) = read(&mut b, &clip)?;
    assert_eq!(after["end_display"], "00:00:04.000", "{after}");
    drop(served);
    // Le dossier de l'épreuve est sous `target/` : un reste ne gêne que le
    // disque, et l'épreuve a déjà dit ce qu'elle mesurait.
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
