//! Un écart calculé sur un état périmé (SV-273) : deux sessions sur deux
//! clones d'un même serveur, ce que le transport HTTP donne à l'agent et à
//! la fenêtre. A lit le clip, B l'écrit, puis A écrit l'écart qu'il a
//! calculé sur sa lecture, en disant dans `seen` ce qu'il a lu.
//!
//! `trim`, `slip` et `slide` bornent la source par la durée du média : le
//! clip doit être posé d'un média importé, donc ffmpeg et `just fixtures`
//! (sous `SVAROG_REQUIRE_FFMPEG`, une fixture absente est une erreur).
//! Chaque attendu est un littéral, ou ce qu'une autre session a lu ;
//! jamais ce que la garde compare.

use serde_json::{Value, json};

use crate::server::SvarogServer;
use crate::testing::{Session, TestResult, Workspace};

use super::super::EDIT;

use self::bench::{Bench, done, fixture, read, refusal, seen};

mod batched;
mod bench;
mod found;
mod linked;
mod racing;
mod shifted;

/// Le critère : A lit le clip, B en rogne la sortie d'une seconde, puis A
/// rogne la sortie d'une seconde de plus en disant ce qu'il a lu. L'écriture
/// de A est refusée par `stale_clip` et n'écrit rien : le rang reste à
/// trois — l'ajout de piste, la pose, le rognage de B —, rien n'est à
/// refaire, et le clip relu est celui que B a laissé, fini en 3 s. Sans la
/// garde, l'écart de A partait de 3 s et le clip finissait en 4 s : la
/// valeur fausse que le ticket décrit, écrite sans refus. Écrite puis
/// défaite avant le refus, elle resterait à refaire.
#[tokio::test]
async fn a_trim_computed_before_another_session_trimmed_is_refused_and_writes_nothing() -> TestResult
{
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
    let (_, left_by_b) = read(&mut bench.b, &clip).await?;

    let mut stale = trim("1/1");
    stale["seen"] = seen(&by_a);
    let refused = refusal(&mut bench.a, EDIT, stale).await?;
    assert_eq!(refused["code"], json!("stale_clip"), "{refused}");
    let (page, after) = read(&mut bench.a, &clip).await?;
    assert_eq!(page["history_position"], json!(3), "{page}");
    assert_eq!(page["redo_position"], json!(0), "{page}");
    assert_eq!(page["next_redo"], json!(null), "{page}");
    assert_eq!(after, left_by_b);
    assert_eq!(after["end_display"], json!("00:00:03.000"), "{after}");
    bench.end().await
}

/// Une écriture sur l'état qu'elle a lu n'est pas refusée : le rognage de
/// A aboutit, le rang avance, et le clip finit où A l'a demandé.
#[tokio::test]
async fn a_trim_on_the_state_it_read_is_written() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let trim = json!({
        "op": "trim", "clip_id": clip, "edge": "out", "delta": "1/1", "mode": "plain",
        "seen": seen(&by_a),
    });
    let written = done(&mut bench.a, EDIT, trim).await?;
    assert_eq!(written["history_position"], json!(3), "{written}");
    let (_, after) = read(&mut bench.b, &clip).await?;
    assert_eq!(after["end_display"], json!("00:00:05.000"), "{after}");
    bench.end().await
}

/// Un clip retiré depuis la lecture n'est pas un clip changé : la garde le
/// laisse au domaine, qui le dit inconnu, sous `command` comme tout refus
/// du domaine. Les deux cas, joués l'un après l'autre, rendent deux codes.
#[tokio::test]
async fn a_clip_removed_since_the_read_is_unknown_not_stale() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let (_, by_a) = read(&mut bench.a, &clip).await?;
    let mut trim = json!({
        "op": "trim", "clip_id": clip, "edge": "out", "delta": "1/1", "mode": "plain",
    });
    trim["seen"] = seen(&by_a);
    let slipped = json!({ "op": "slip", "clip_id": clip, "delta": "1/1" });
    done(&mut bench.b, EDIT, slipped).await?;
    let stale = refusal(&mut bench.a, EDIT, trim.clone()).await?;

    let removed = json!({ "op": "ripple_delete", "track_id": bench.track, "clip_id": clip });
    done(&mut bench.b, EDIT, removed).await?;
    let unknown = refusal(&mut bench.a, EDIT, trim).await?;
    assert_eq!(unknown["code"], json!("command"), "{unknown}");
    assert_eq!(unknown["details"]["source"]["code"], json!("unknown_clip"));
    assert_eq!(stale["code"], json!("stale_clip"), "{stale}");
    assert_ne!(stale["code"], unknown["code"]);
    bench.end().await
}

/// Sans `seen`, rien ne change pour un client qui ne l'envoie pas : l'écart
/// s'applique au clip tel qu'il est. C'est le piège du ticket, gardé
/// ouvert à qui ne dit pas ce qu'il a lu — A rogne la sortie d'une seconde
/// de plus après que B l'a reculée d'une, et le clip finit en 4 s, non en
/// 5 s comme A l'a vu calculer.
#[tokio::test]
async fn without_seen_the_delta_applies_to_the_clip_as_it_now_is() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 4)]).await?;
    let clip = bench.clips[0].clone();
    let trim = |delta: &str| {
        json!({
            "op": "trim", "clip_id": clip, "edge": "out", "delta": delta, "mode": "plain",
        })
    };
    done(&mut bench.b, EDIT, trim("-1/1")).await?;
    let written = done(&mut bench.a, EDIT, trim("1/1")).await?;
    assert_eq!(written["history_position"], json!(4), "{written}");
    let (_, after) = read(&mut bench.a, &clip).await?;
    assert_eq!(after["end_display"], json!("00:00:04.000"), "{after}");
    bench.end().await
}
