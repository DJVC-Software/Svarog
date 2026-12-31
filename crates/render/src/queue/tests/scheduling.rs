//! Ce que la file lance, dans quel ordre, et ce qu'elle en dit ensuite.

use super::*;

#[test]
fn with_one_worker_the_second_job_is_not_started_while_the_first_runs() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let first = queue.submit(job("a.mp4")?);
    let second = queue.submit(job("b.mp4")?);
    let third = queue.submit(job("c.mp4")?);

    assert_eq!(
        launched.recv_timeout(RENDEZVOUS)?,
        first,
        "le premier soumis part le premier"
    );
    assert_eq!(
        launched.recv_timeout(QUIET).err(),
        Some(RecvTimeoutError::Timeout),
        "un seul fil : rien d'autre ne part tant que le premier tourne"
    );
    assert!(matches!(queue.status(second), Some(RenderStatus::Queued)));
    assert!(matches!(queue.status(third), Some(RenderStatus::Queued)));

    engine.finish(first, Ok(done("a.mp4")?))?;
    assert_eq!(
        launched.recv_timeout(RENDEZVOUS)?,
        second,
        "le deuxième part quand le premier a rendu son issue"
    );
    assert!(
        matches!(queue.status(third), Some(RenderStatus::Queued)),
        "le troisième attend toujours"
    );

    engine.finish(second, Ok(done("b.mp4")?))?;
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, third);
    engine.finish(third, Ok(done("c.mp4")?))?;
    Ok(())
}

/// Le versant « N en option » du contrat, que la concurrence 1 ne peut
/// pas garder : avec un seul fil demandé, une file qui ignorerait le
/// paramètre se comporterait exactement comme celle qu'on veut.
#[test]
fn with_two_workers_two_jobs_run_at_once_and_the_third_waits() -> TestResult {
    let (engine, launched, queue) = queue(2)?;
    let first = queue.submit(job("a.mp4")?);
    let second = queue.submit(job("b.mp4")?);
    let third = queue.submit(job("c.mp4")?);

    // Deux fils prennent la tête de la file chacun de leur côté et
    // appellent le moteur hors du verrou : l'ordre de leurs deux
    // lancements ne se prédit pas, seul leur ensemble se juge.
    let mut running = [
        launched.recv_timeout(RENDEZVOUS)?,
        launched.recv_timeout(RENDEZVOUS)?,
    ];
    running.sort_unstable();
    assert_eq!(
        running,
        [first, second],
        "deux fils demandés, les deux premiers rendus partent"
    );
    assert_eq!(
        launched.recv_timeout(QUIET).err(),
        Some(RecvTimeoutError::Timeout),
        "deux fils et pas trois : le troisième rendu n'a rien lancé"
    );
    assert!(matches!(queue.status(third), Some(RenderStatus::Queued)));

    engine.finish(first, Ok(done("a.mp4")?))?;
    assert_eq!(
        launched.recv_timeout(RENDEZVOUS)?,
        third,
        "le fil libéré prend le troisième"
    );

    engine.finish(second, Ok(done("b.mp4")?))?;
    engine.finish(third, Ok(done("c.mp4")?))?;
    Ok(())
}

#[test]
fn a_refused_start_fails_the_job_and_frees_the_worker() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let refused = queue.submit(job(REFUSED)?);
    let next = queue.submit(job("ensuite.mp4")?);

    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, refused);
    assert_eq!(
        launched.recv_timeout(RENDEZVOUS)?,
        next,
        "un refus au lancement ne prend pas le fil avec lui"
    );
    assert!(
        matches!(
            queue.status(refused),
            Some(RenderStatus::Failed(Error::EmptyGraph))
        ),
        "le refus du moteur est l'état du rendu, tel qu'il l'a nommé"
    );

    engine.finish(next, Ok(done("ensuite.mp4")?))?;
    Ok(())
}

#[test]
fn the_last_progress_block_is_what_running_reports() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);
    assert!(
        matches!(queue.status(id), Some(RenderStatus::Running(None))),
        "rien n'est encore mesuré : un bloc à zéro serait inventé"
    );

    engine.push(id, block(10)?)?;
    engine.push(id, block(60)?)?;
    let seen = match queue.status(id) {
        Some(RenderStatus::Running(Some(seen))) => seen,
        other => return Err(format!("attendu un rendu en cours mesuré, obtenu {other:?}").into()),
    };
    assert_eq!(seen, block(60)?, "le dernier bloc reçu, pas le premier");

    engine.finish(id, Ok(done("a.mp4")?))?;
    Ok(())
}

#[test]
fn the_outcome_is_read_twice_after_the_single_wait() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);
    engine.finish(id, Ok(done("a.mp4")?))?;

    let first = terminal(&queue, id)?;
    let second = queue
        .status(id)
        .ok_or("le rendu s'est perdu entre deux lectures")?;
    for status in [&first, &second] {
        match status {
            RenderStatus::Done(result) => {
                assert_eq!(result.path, PathBuf::from("a.mp4"));
                assert_eq!(result.duration, Timecode::new(5, 1)?);
            }
            other => return Err(format!("attendu un rendu fini, obtenu {other:?}").into()),
        }
    }
    Ok(())
}

#[test]
fn a_progress_block_after_the_outcome_leaves_the_terminal_state() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);
    engine.finish(id, Ok(done("a.mp4")?))?;
    assert!(matches!(terminal(&queue, id)?, RenderStatus::Done(_)));

    // Une tâche de suivi en retard pousse un dernier bloc.
    engine.push(id, block(100)?)?;
    assert!(
        matches!(queue.status(id), Some(RenderStatus::Done(_))),
        "un bloc arrivé après l'issue a fait repartir le rendu"
    );
    Ok(())
}

#[test]
fn an_unknown_identifier_has_neither_status_nor_cancellation() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let known = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, known);

    let unknown = RenderId(known.0 + 1);
    assert!(queue.status(unknown).is_none());
    assert!(queue.cancel(unknown).is_none());

    engine.finish(known, Ok(done("a.mp4")?))?;
    Ok(())
}

#[test]
fn the_list_is_ordered_by_identifier() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let first = queue.submit(job("a.mp4")?);
    let second = queue.submit(job("b.mp4")?);
    let third = queue.submit(job("c.mp4")?);

    // Le premier finit : les trois états diffèrent, donc un classement
    // par état se verrait.
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, first);
    engine.finish(first, Ok(done("a.mp4")?))?;
    terminal(&queue, first)?;

    let listed: Vec<RenderId> = queue.list().iter().map(|entry| entry.id).collect();
    assert_eq!(
        listed,
        [first, second, third],
        "l'ordre est celui des soumissions, quel que soit l'état"
    );
    Ok(())
}
