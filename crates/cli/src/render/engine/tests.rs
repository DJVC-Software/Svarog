//! Ce que le gestionnaire d'interruption fait, éprouvé sans interruption.
//!
//! Le signal lui-même ne se livre pas ici (le journal des tickets),
//! mais tout ce que la tâche en fait est du code ordinaire : [`stop`] est
//! le seul appel qu'elle passe, [`stop_named`] est ce qu'elle joue une
//! fois le signal reçu, et [`Engine::watch`] est le câblage qui lui nomme
//! le rendu. Les trois sont éprouvés sur le moteur d'épreuve, sans
//! ffmpeg — donc sur un poste nu aussi.

use std::time::{Duration, Instant};

use svarog_render::RenderStatus;

use super::super::scripted;
use super::super::scripted::Script;
use super::*;

type TestResult = Result<(), Box<dyn std::error::Error>>;

/// Au-delà, la file n'a pas consigné ce qu'on attend : c'est un échec.
const DEADLINE: Duration = Duration::from_secs(10);

/// Entre deux lectures de l'état.
const BEAT: Duration = Duration::from_millis(5);

/// Attend que l'état du rendu `id` réponde à `wanted`.
///
/// Attendre plutôt qu'échantillonner : un rendu tout juste soumis n'est
/// pas encore pris par le fil de la file, et l'arrêter à cet instant-là le
/// retirerait de l'attente sans qu'aucun moteur ne l'ait vu — un test qui
/// juge ce que l'ordonnanceur a bien voulu lui montrer ne juge rien.
fn awaited(queue: &RenderQueue, id: RenderId, wanted: fn(&RenderStatus) -> bool) -> bool {
    let deadline = Instant::now() + DEADLINE;
    while Instant::now() < deadline {
        if queue.status(id).as_ref().is_some_and(wanted) {
            return true;
        }
        std::thread::sleep(BEAT);
    }
    false
}

fn running(status: &RenderStatus) -> bool {
    matches!(status, RenderStatus::Running(_))
}

fn cancelled(status: &RenderStatus) -> bool {
    matches!(status, RenderStatus::Cancelled)
}

/// Un rendu que le moteur d'épreuve tient déjà, et la file qui le porte.
fn running_render(
    script: &Arc<Script>,
) -> Result<(Arc<RenderQueue>, RenderId), Box<dyn std::error::Error>> {
    let queue = scripted::queue(script, Vec::new())?;
    let id = queue.submit(scripted::job("arrêté.mp4")?);
    if !awaited(&queue, id, running) {
        return Err("le moteur n'a pas pris le rendu".into());
    }
    Ok((queue, id))
}

/// Ce que le guetteur déclenche sur un rendu que le moteur tient déjà :
/// la file consigne l'arrêt, et le moteur voit passer la demande. Ôter
/// l'appel à `queue.cancel` du corps de [`stop`] fait tomber ce test.
#[test]
fn the_interrupt_handler_stops_the_render_it_was_given() -> TestResult {
    let script = Arc::new(Script::default());
    let (queue, id) = running_render(&script)?;
    stop(&Arc::downgrade(&queue), id);
    assert!(
        awaited(&queue, id, cancelled),
        "la file n'a pas consigné l'arrêt : {:?}",
        queue.status(id)
    );
    assert!(script.saw_cancel(), "l'arrêt n'a pas été demandé au moteur");
    Ok(())
}

/// Le câblage entier, moins l'attente du signal : le guetteur attend
/// qu'on lui nomme un rendu, [`Engine::watch`] le lui nomme, et le rendu
/// s'arrête. Vider `watch` de son envoi fait tomber ce test.
#[test]
fn naming_the_render_to_the_watcher_stops_it() -> TestResult {
    let script = Arc::new(Script::default());
    let (queue, id) = running_render(&script)?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .enable_all()
        .build()?;
    let (named, awaiting) = oneshot::channel();
    runtime.spawn(stop_named(awaiting));
    let mut engine = Engine {
        queue: Arc::clone(&queue),
        named: Some(named),
        runtime,
    };
    engine.watch(id);
    assert!(
        awaited(&queue, id, cancelled),
        "la file n'a pas consigné l'arrêt : {:?}",
        queue.status(id)
    );
    assert!(script.saw_cancel(), "l'arrêt n'a pas été demandé au moteur");
    Ok(())
}

/// Le guetteur survit à la file : il n'en tient qu'un `Weak`, et une file
/// déjà tombée n'a plus de rendu à arrêter.
///
/// C'est la contrepartie du `Weak` : traiter l'échec d'`upgrade` comme
/// impossible — un `unreachable!`, une indirection sur `Option` — ferait
/// tomber ce test au lieu d'emporter le processus à la fermeture.
#[test]
fn a_handler_that_outlives_the_queue_asks_nothing() -> TestResult {
    let script = Arc::new(Script::default());
    let queue = scripted::queue(&script, Vec::new())?;
    let id = queue.submit(scripted::job("abandonné.mp4")?);
    let weak = Arc::downgrade(&queue);
    drop(queue);
    assert!(
        weak.upgrade().is_none(),
        "la file a survécu à son dernier Arc"
    );
    stop(&weak, id);
    Ok(())
}
