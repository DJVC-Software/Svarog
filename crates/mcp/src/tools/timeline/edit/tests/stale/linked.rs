//! Un lien posé entre la lecture et l'écriture : le cas que la garde de la
//! fenêtre ne voit pas et laisse au serveur (`crates/review`,
//! `domain/edit/guard.rs`), joué par deux sessions.

use std::error::Error as StdError;

use super::super::seen::linked_seen;
use super::*;

/// A lit un clip seul ; B pose une seconde piste, un clip dessus, et le lie
/// au premier. Le rognage que A a calculé, dit avec ce qu'il a lu, est
/// exact pour son clip, mais rognerait aussi celui de B, qu'il n'a pas vu :
/// refusé par `stale_clip` sans rien écrire — rang à cinq, rien à refaire,
/// le clip de B relu tel que B l'a laissé, fini en 4 s. Relu, avec ses
/// liens, le même rognage passe et finit les deux en 3 s.
#[tokio::test]
async fn a_trim_read_before_a_link_was_posed_is_refused_and_writes_nothing() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let other = linked_by_b(&mut bench, &by_a).await?;
    let (_, left_by_b) = read(&mut bench.b, &other).await?;

    let mut trim = json!({
        "op": "trim", "clip_id": clip, "edge": "out", "delta": "-1/1", "mode": "plain",
    });
    trim["seen"] = seen(&by_a);
    let refused = refusal(&mut bench.a, EDIT, trim.clone()).await?;
    assert_eq!(refused["code"], json!("stale_clip"), "{refused}");
    let (page, after) = read(&mut bench.a, &other).await?;
    assert_eq!(page["history_position"], json!(5), "{page}");
    assert_eq!(page["redo_position"], json!(0), "{page}");
    assert_eq!(after, left_by_b);
    assert_eq!(after["end_display"], json!("00:00:04.000"), "{after}");

    let (page, now) = read(&mut bench.a, &clip).await?;
    trim["seen"] = linked_seen(&page, &now);
    let written = done(&mut bench.a, EDIT, trim).await?;
    assert_eq!(written["history_position"], json!(6), "{written}");
    for id in [&clip, &other] {
        let (_, after) = read(&mut bench.b, id).await?;
        assert_eq!(after["end_display"], json!("00:00:03.000"), "{after}");
    }
    bench.end().await
}

/// Ce que B écrit après la lecture de A : une piste son « A2 », un clip
/// du même média que `read` en zéro, la source de 2 s à 6 s, lié au clip
/// que `read` décrit. Rend le clip posé.
async fn linked_by_b(bench: &mut Bench, read: &Value) -> Result<Value, Box<dyn StdError>> {
    let track = json!({ "op": "add_track", "kind": "audio", "name": "A2" });
    let track = done(&mut bench.b, EDIT, track).await?["created_track_ids"][0].clone();
    let source = json!({ "media_id": read["media_id"], "start": "2/1", "duration": "4/1" });
    let insert = json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source });
    let other = done(&mut bench.b, EDIT, insert).await?["created_clip_ids"][0].clone();
    let link = json!({ "op": "link", "clip_ids": [read["id"], other] });
    done(&mut bench.b, EDIT, link).await?;
    Ok(other)
}
