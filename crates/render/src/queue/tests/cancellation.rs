//! Ce qu'annuler veut dire selon l'endroit où le rendu en est — y compris
//! quand c'est la file entière qu'on abandonne.

use super::*;

/// Attend que le moteur ne soit plus tenu que par le test.
///
/// Un fil de la file tient un `Arc` sur l'état partagé, donc sur le
/// moteur : tant que le compte ne retombe pas à un, un fil est resté. Le
/// moteur est le seul observable disponible — la file ne joint pas, et
/// `thread::Builder` ne rend rien à qui n'a pas gardé sa poignée.
fn wait_for_engine_alone(engine: &Arc<Engine>) -> TestResult {
    let deadline = Instant::now() + RENDEZVOUS;
    while Instant::now() < deadline {
        if Arc::strong_count(engine) == 1 {
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(2));
    }
    Err("un fil de la file tient encore le moteur".into())
}

#[test]
fn a_job_cancelled_while_queued_is_never_started() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let running = queue.submit(job("a.mp4")?);
    let dropped = queue.submit(job("b.mp4")?);
    let after = queue.submit(job("c.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, running);

    assert!(
        matches!(queue.cancel(dropped), Some(RenderStatus::Cancelled)),
        "annulée avant d'avoir démarré, la tâche s'arrête tout de suite"
    );
    engine.finish(running, Ok(done("a.mp4")?))?;

    assert_eq!(
        launched.recv_timeout(RENDEZVOUS)?,
        after,
        "le fil saute la tâche annulée et prend la suivante"
    );
    assert!(matches!(
        queue.status(dropped),
        Some(RenderStatus::Cancelled)
    ));

    engine.finish(after, Ok(done("c.mp4")?))?;
    Ok(())
}

#[test]
fn cancelling_a_running_job_asks_the_engine_without_changing_its_state() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);

    assert!(
        matches!(queue.cancel(id), Some(RenderStatus::Running(_))),
        "l'arrêt d'un rendu qui tourne est une demande, pas un fait"
    );
    assert!(
        engine.asked_to_stop(id)?,
        "la demande n'est pas arrivée jusqu'au moteur"
    );

    engine.finish(id, Err(Error::Cancelled))?;
    assert!(matches!(terminal(&queue, id)?, RenderStatus::Cancelled));
    Ok(())
}

#[test]
fn a_cancelled_outcome_is_not_reported_as_failed() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);

    engine.finish(id, Err(Error::Cancelled))?;
    match terminal(&queue, id)? {
        RenderStatus::Cancelled => Ok(()),
        // La CLI (SV-172) sort en 4 quand on l'interrompt et en 3 quand
        // elle échoue : les fondre lui ferait rendre le mauvais code.
        other => Err(format!("attendu un rendu annulé, obtenu {other:?}").into()),
    }
}

#[test]
fn a_failed_outcome_keeps_the_error_the_engine_named() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);

    engine.finish(
        id,
        Err(Error::Spawn {
            kind: io::ErrorKind::NotFound,
        }),
    )?;
    match terminal(&queue, id)? {
        // SV-152 tirera son code de la variante, pas d'une chaîne.
        RenderStatus::Failed(Error::Spawn { kind }) => {
            assert_eq!(kind, io::ErrorKind::NotFound);
            Ok(())
        }
        other => Err(format!("attendu l'échec que le moteur a nommé, obtenu {other:?}").into()),
    }
}

#[test]
fn cancelling_a_finished_job_returns_its_state_unchanged() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);
    engine.finish(id, Ok(done("a.mp4")?))?;
    assert!(matches!(terminal(&queue, id)?, RenderStatus::Done(_)));

    // Idempotent (ADR 0007) : deux fois de suite, le même état, et aucun
    // refus.
    for _ in 0..2 {
        match queue.cancel(id) {
            Some(RenderStatus::Done(result)) => assert_eq!(result.path, PathBuf::from("a.mp4")),
            other => return Err(format!("attendu le rendu fini, obtenu {other:?}").into()),
        }
    }
    Ok(())
}

/// Abandonner la file arrête ce qui tourne (`Drop` -> `stop` ->
/// `State::stop_all`), et c'est la seule demande d'arrêt que personne
/// n'aura formulée rendu par rendu.
#[test]
fn dropping_the_queue_asks_the_running_render_to_stop() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let id = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);
    assert!(
        !engine.asked_to_stop(id)?,
        "rien n'a encore été demandé : l'assertion d'après ne prouverait rien"
    );

    drop(queue);
    assert!(
        engine.asked_to_stop(id)?,
        "la file abandonnée n'a pas demandé l'arrêt du rendu en cours"
    );

    // Le fil est encore dans l'attente de l'issue : la lui donner est ce
    // qui le laisse sortir, et le moteur ne doit plus être tenu que par
    // le test.
    engine.finish(id, Err(Error::Cancelled))?;
    wait_for_engine_alone(&engine)
}

/// Le même arrêt, sur des fils garés : sans le réveil de `stop` ni le
/// bras `stopping` de `worker::next`, ils attendraient à vie une tâche
/// que personne ne soumettra, en retenant l'exécuteur du moteur.
#[test]
fn dropping_an_idle_queue_releases_its_parked_threads() -> TestResult {
    let (engine, _launched, queue) = queue(2)?;
    // Laisser les fils se garer pour de bon. Abandonnée à l'instant de sa
    // naissance, la file les cueillerait avant leur premier verrou : ils
    // sortiraient sur `stopping` sans que le réveil ait rien à faire, et
    // le retirer ne se verrait pas. Rien à claim et rien qui tourne : au
    // bout de QUIET, un fil ne peut être que garé.
    std::thread::sleep(QUIET);
    assert_eq!(
        Arc::strong_count(&engine),
        2,
        "la file tient le moteur tant qu'elle vit"
    );

    drop(queue);
    wait_for_engine_alone(&engine)
}
