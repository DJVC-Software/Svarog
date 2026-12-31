//! Ce que la file oublie, et ce qu'elle ne peut pas oublier.

use super::*;

/// Le plafond, écrit ici en clair.
///
/// Le relire dans la file ferait un test qui ne peut pas échouer : il
/// passerait avec n'importe quelle valeur, celle du code comprise.
const KEPT: usize = 50;

#[test]
fn beyond_fifty_terminal_jobs_the_oldest_are_forgotten() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    let mut submitted: Vec<RenderId> = Vec::new();
    for n in 0..=KEPT {
        submitted.push(queue.submit(job(&format!("{n}.mp4"))?));
    }

    for (n, id) in submitted.iter().enumerate() {
        assert_eq!(launched.recv_timeout(RENDEZVOUS)?, *id);
        engine.finish(*id, Ok(done(&format!("{n}.mp4"))?))?;
    }
    let last = *submitted.last().ok_or("aucune tâche soumise")?;
    terminal(&queue, last)?;

    let oldest = *submitted.first().ok_or("aucune tâche soumise")?;
    assert!(
        queue.status(oldest).is_none(),
        "le plus ancien rendu terminé n'a pas été oublié"
    );
    assert!(
        queue.status(submitted[1]).is_some(),
        "le suivant a été oublié avec lui"
    );
    assert_eq!(queue.list().len(), KEPT);
    Ok(())
}

/// Le plafond compte les rendus dans l'ordre où ils finissent, non dans
/// celui où ils ont été nommés.
///
/// À concurrence 1 les deux ordres coïncident toujours ; il faut deux
/// fils, et un premier soumis qui finit le dernier, pour que l'écart
/// existe. Évincer par identifiant oublierait ici l'issue à l'instant même
/// où elle s'écrit, et `status` rendrait `None` pour un rendu réussi.
#[test]
fn the_render_that_finishes_last_is_not_forgotten_for_having_been_named_first() -> TestResult {
    let (engine, launched, queue) = queue(2)?;
    let slow = queue.submit(job("lent.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, slow);

    // Le second fil mène KEPT rendus à leur terme pendant que le premier
    // tient le rendu lent : le plafond est alors atteint tout juste, et
    // le prochain à finir en évince un.
    for n in 0..KEPT {
        let id = queue.submit(job(&format!("{n}.mp4"))?);
        assert_eq!(launched.recv_timeout(RENDEZVOUS)?, id);
        engine.finish(id, Ok(done(&format!("{n}.mp4"))?))?;
        terminal(&queue, id)?;
    }

    engine.finish(slow, Ok(done("lent.mp4")?))?;
    match terminal(&queue, slow)? {
        RenderStatus::Done(result) => assert_eq!(result.path, PathBuf::from("lent.mp4")),
        other => return Err(format!("attendu le rendu lent abouti, obtenu {other:?}").into()),
    }
    Ok(())
}

/// L'autre porte de la rétention : un rendu annulé avant son lancement
/// devient terminal sans passer par un fil, et compte donc lui aussi.
///
/// Un agent qui soumettrait puis annulerait en boucle ferait sinon
/// grossir la file sans plafond (docs/INGENIERIE.md § 4.4).
#[test]
fn cancelled_jobs_count_towards_the_cap_like_finished_ones() -> TestResult {
    let (engine, launched, queue) = queue(1)?;
    // Le seul fil est pris : plus rien ne démarrera, et tout ce qui suit
    // s'annule avant d'avoir tourné.
    let running = queue.submit(job("a.mp4")?);
    assert_eq!(launched.recv_timeout(RENDEZVOUS)?, running);

    let mut cancelled: Vec<RenderId> = Vec::new();
    for n in 0..=KEPT {
        let id = queue.submit(job(&format!("{n}.mp4"))?);
        cancelled.push(id);
        assert!(matches!(queue.cancel(id), Some(RenderStatus::Cancelled)));
    }

    let oldest = *cancelled.first().ok_or("aucune tâche annulée")?;
    assert!(
        queue.status(oldest).is_none(),
        "la plus ancienne annulation n'a pas été oubliée"
    );
    assert!(
        queue.status(cancelled[1]).is_some(),
        "la suivante a été oubliée avec elle"
    );
    assert!(
        matches!(queue.status(running), Some(RenderStatus::Running(_))),
        "un rendu qui tourne ne s'oublie jamais"
    );

    engine.finish(running, Ok(done("a.mp4")?))?;
    Ok(())
}
