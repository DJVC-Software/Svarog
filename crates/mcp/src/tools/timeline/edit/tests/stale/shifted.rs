//! `slip` et `slide`, les deux autres écarts relatifs : la même épreuve que
//! le rognage, puis l'écriture refaite sur l'état relu, qui passe.

use super::*;

/// A lit le clip, B en glisse la source d'une seconde vers la fin, et le
/// glissement que A avait calculé est refusé sans rien écrire : rang à
/// trois, source de B, commencée en 3 s. Relu, le même glissement passe,
/// et la source revient en 2 s.
#[tokio::test]
async fn a_slip_computed_before_another_session_slipped_is_refused_then_passes_reread() -> TestResult
{
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let slip = |delta: &str| json!({ "op": "slip", "clip_id": clip, "delta": delta });
    done(&mut bench.b, EDIT, slip("1/1")).await?;
    let (_, left_by_b) = read(&mut bench.b, &clip).await?;

    let mut stale = slip("-1/1");
    stale["seen"] = seen(&by_a);
    let refused = refusal(&mut bench.a, EDIT, stale).await?;
    assert_eq!(refused["code"], json!("stale_clip"), "{refused}");
    let (page, after) = read(&mut bench.a, &clip).await?;
    assert_eq!(page["history_position"], json!(3), "{page}");
    assert_eq!(after, left_by_b);
    assert_eq!(after["source"]["start_display"], json!("00:00:03.000"));

    let mut fresh = slip("-1/1");
    fresh["seen"] = seen(&after);
    let written = done(&mut bench.a, EDIT, fresh).await?;
    assert_eq!(written["history_position"], json!(4), "{written}");
    let (_, after) = read(&mut bench.b, &clip).await?;
    assert_eq!(after["source"]["start_display"], json!("00:00:02.000"));
    bench.end().await
}

/// Trois clips bout à bout ; A lit celui du milieu, B le fait glisser
/// d'une seconde vers la fin, et le glissement de A est refusé : rang à
/// cinq, le clip du milieu en 3 s, où B l'a mis. Relu, le même glissement
/// passe et le ramène en 2 s.
#[tokio::test]
async fn a_slide_computed_before_another_session_slid_is_refused_then_passes_reread() -> TestResult
{
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let pieces = [(0, 0, 2), (2, 3, 2), (4, 6, 2)];
    let mut bench = Bench::new(&workspace, &media, &pieces).await?;
    let middle = bench.clips[1].clone();
    let (_, by_a) = read(&mut bench.a, &middle).await?;
    let slide = |delta: &str| json!({ "op": "slide", "clip_id": middle, "delta": delta });
    done(&mut bench.b, EDIT, slide("1/1")).await?;
    let (_, left_by_b) = read(&mut bench.b, &middle).await?;

    let mut stale = slide("-1/1");
    stale["seen"] = seen(&by_a);
    let refused = refusal(&mut bench.a, EDIT, stale).await?;
    assert_eq!(refused["code"], json!("stale_clip"), "{refused}");
    let (page, after) = read(&mut bench.a, &middle).await?;
    assert_eq!(page["history_position"], json!(5), "{page}");
    assert_eq!(after, left_by_b);
    assert_eq!(after["position_display"], json!("00:00:03.000"), "{after}");

    let mut fresh = slide("-1/1");
    fresh["seen"] = seen(&after);
    let written = done(&mut bench.a, EDIT, fresh).await?;
    assert_eq!(written["history_position"], json!(6), "{written}");
    let (_, after) = read(&mut bench.b, &middle).await?;
    assert_eq!(after["position_display"], json!("00:00:02.000"), "{after}");
    bench.end().await
}
