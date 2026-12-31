//! La garde dans un lot (SV-403) : `seen` se juge sur l'état d'avant le
//! lot, et une garde périmée au rang k refuse le lot entier à ce rang.

use super::*;

/// A lit le clip, B en rogne la sortie, puis A envoie un lot dont la
/// seconde opération rogne en disant ce qu'il a lu : `batch_failed` au rang
/// 1, `stale_clip` en source, et rien n'est écrit — pas même le marqueur du
/// rang 0. Le rang reste à trois : l'ajout de piste, la pose, le rognage
/// de B.
#[tokio::test]
async fn a_stale_seen_in_a_batch_refuses_the_whole_batch_at_its_rank() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let trim = |delta: &str| {
        json!({
            "op": "trim", "clip_id": clip, "edge": "out", "delta": delta, "mode": "plain",
        })
    };
    done(&mut bench.b, EDIT, trim("-1/1")).await?;
    let mut stale = trim("1/1");
    stale["seen"] = seen(&by_a);
    let marker = json!({ "op": "set_marker", "at": "1/1", "label": "m", "color": "red" });
    let lot = json!({ "op": "batch", "ops": [marker, stale] });
    let refused = refusal(&mut bench.a, EDIT, lot).await?;
    assert_eq!(refused["code"], json!("batch_failed"), "{refused}");
    assert_eq!(refused["details"]["index"], json!(1), "{refused}");
    assert_eq!(refused["details"]["source"]["code"], json!("stale_clip"));
    let (page, _) = read(&mut bench.a, &clip).await?;
    assert_eq!(page["history_position"], json!(3), "{page}");
    assert_eq!(page["markers"], json!([]), "{page}");
    bench.end().await
}
