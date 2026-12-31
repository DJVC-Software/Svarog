//! Ce que le refus rend, et ce qu'il garde d'une écriture rejouée.

use super::*;

/// Le refus nomme le clip, et le porte tel que `timeline_inspect` le rend :
/// de quoi recalculer l'écart sans relire. B a rogné l'entrée d'une
/// seconde, et l'entrée que le refus porte est celle que B relit, en 1 s
/// sur la piste et en 3 s dans la source.
#[tokio::test]
async fn the_refusal_names_the_clip_and_carries_it_as_it_now_is() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let trim = json!({
        "op": "trim", "clip_id": clip, "edge": "in", "delta": "1/1", "mode": "plain",
    });
    done(&mut bench.b, EDIT, trim.clone()).await?;
    let (_, left_by_b) = read(&mut bench.b, &clip).await?;

    let mut stale = trim;
    stale["seen"] = seen(&by_a);
    let refused = refusal(&mut bench.a, EDIT, stale).await?;
    assert_eq!(refused["details"]["clip"], clip, "{refused}");
    let found = &refused["details"]["found"];
    assert_eq!(*found, left_by_b, "{refused}");
    assert_eq!(found["position_display"], json!("00:00:01.000"), "{found}");
    assert_eq!(found["source"]["start_display"], json!("00:00:03.000"));
    bench.end().await
}

/// Une écriture dont la réponse s'est perdue se rejoue avec le même `seen`
/// sans s'appliquer deux fois : la première a changé le clip, et la
/// seconde le trouve changé. Le clip finit en 3 s, non en 2 s, et le rang
/// reste à trois — l'ajout de piste, la pose, le seul rognage.
#[tokio::test]
async fn a_trim_replayed_with_the_same_seen_is_not_written_twice() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let trim = json!({
        "op": "trim", "clip_id": clip, "edge": "out", "delta": "-1/1", "mode": "plain",
        "seen": seen(&by_a),
    });
    done(&mut bench.a, EDIT, trim.clone()).await?;
    let replayed = refusal(&mut bench.a, EDIT, trim).await?;
    assert_eq!(replayed["code"], json!("stale_clip"), "{replayed}");
    let (page, after) = read(&mut bench.b, &clip).await?;
    assert_eq!(page["history_position"], json!(3), "{page}");
    assert_eq!(after["end_display"], json!("00:00:03.000"), "{after}");
    bench.end().await
}
