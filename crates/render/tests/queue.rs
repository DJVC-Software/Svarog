//! Le critère d'acceptation de SV-080, lu au journal : trois tâches
//! soumises, concurrence 1, et la deuxième sans processus tant que la
//! première tourne.
//!
//! L'observable est la transcription, relue entière et dans l'ordre : il
//! ne s'agit pas d'aller regarder « pendant que la première tourne » —
//! une lecture qui arriverait trop tard se sauterait elle-même, et un
//! test qui se saute est un test qui ne peut pas échouer. On attend donc
//! que les trois rendus soient finis, puis on vérifie qu'entre le
//! « rendu lancé » d'un rendu et le « ffmpeg terminé » qui porte le même
//! `render=`, aucun autre « rendu lancé » n'apparaît.
//!
//! Deux précautions sur les deux aiguilles :
//! - « rendu lancé » (`ffmpeg.rs`) est écrite **avant** le lancement du
//!   processus, entre la préparation disque et `Command::start` : elle
//!   marque la décision de lancer, la meilleure trace disponible, et
//!   celle que le ticket nomme ;
//! - « ffmpeg terminé » (`ffmpeg/follow.rs`) n'est **pas** écrite quand
//!   le suivi s'arrête en route (annulation, lecture interrompue) : les
//!   trois rendus du test doivent aboutir normalement, ce qu'il vérifie.
//!
//! L'appariement sur `render=` n'est immédiat que parce que la file et
//! l'adaptateur partagent un seul espace d'identifiants.
//!
//! L'abonné est celui de tout le processus : l'adaptateur journalise
//! depuis un fil de l'exécuteur (`common/journal.rs` dit pourquoi).
//!
//! Sans ffmpeg utilisable sur ce poste, ou sans police connue, le test le
//! dit sur stderr et rend `Ok(())`, comme `tests/renderer.rs` — **sur un
//! poste nu il ne prouve donc rien** ; c'est
//! `queue::tests::scheduling::with_one_worker_the_second_job_is_not_started_while_the_first_runs`
//! qui tient la garde.

// Ce que le poste apporte se dit au lecteur du journal de test ; l'abonné
// posé ici ne capture que le crate, stderr est ce qu'il reste.
#![allow(clippy::print_stderr)]

use std::error::Error as StdError;
use std::fs;
use std::num::NonZeroUsize;
use std::path::Path;
use std::sync::Arc;
use std::time::{Duration, Instant};

use svarog_media::{FfmpegBinaries, ProxyPolicy};
use svarog_render::{FfmpegRenderer, RenderId, RenderQueue, RenderStatus};

mod common;

use common::journal::Journal;
use common::multitrack;

type TestResult = Result<(), Box<dyn StdError>>;

/// Combien de rendus le critère demande.
const RENDERS: usize = 3;

/// Combien de tâches sont soumises puis annulées entre le premier rendu
/// et les suivants, pour que l'espace d'identifiants de la file ne
/// puisse plus coïncider avec celui d'un compteur d'adaptateur.
const SKIPPED: usize = 2;

/// Au-delà, les rendus ne finiront pas : c'est le test qui abandonne, la
/// file ne sait pas attendre et ne doit pas apprendre.
const DEADLINE: Duration = Duration::from_secs(150);

/// L'identifiant que porte le champ `render=` d'une ligne.
fn render_field(line: &str) -> Option<String> {
    let tail = line.split("render=").nth(1)?;
    let digits: String = tail.chars().take_while(char::is_ascii_digit).collect();
    (!digits.is_empty()).then_some(digits)
}

/// Les rendus lancés, dans l'ordre, tels que le journal les nomme.
fn launched_ids(lines: &[String]) -> Result<Vec<String>, Box<dyn StdError>> {
    let mut named = Vec::new();
    for line in lines {
        if line.contains("INFO") && line.contains("rendu lancé") {
            named.push(render_field(line).ok_or("« rendu lancé » sans champ render=")?);
        }
    }
    Ok(named)
}

/// `true` quand plus rien ne changera cet état.
///
/// Redit ici plutôt qu'emprunté à la file : un test qui relirait le
/// jugement du code sous test ne jugerait rien.
fn finished(status: &RenderStatus) -> bool {
    matches!(
        status,
        RenderStatus::Done(_) | RenderStatus::Failed(_) | RenderStatus::Cancelled
    )
}

/// Attend que les rendus `ids` soient terminés, et rend leurs états.
fn settled(queue: &RenderQueue, ids: &[RenderId]) -> Result<Vec<RenderStatus>, Box<dyn StdError>> {
    let deadline = Instant::now() + DEADLINE;
    while Instant::now() < deadline {
        let seen: Vec<RenderStatus> = queue
            .list()
            .into_iter()
            .filter(|entry| ids.contains(&entry.id))
            .map(|entry| entry.status)
            .collect();
        if seen.len() == ids.len() && seen.iter().all(finished) {
            return Ok(seen);
        }
        std::thread::sleep(Duration::from_millis(50));
    }
    Err("les rendus soumis n'ont pas fini".into())
}

/// Entre le lancement d'un rendu et sa fin, aucun autre lancement.
fn assert_one_process_at_a_time(lines: &[String]) -> TestResult {
    let mut running: Option<String> = None;
    let mut launched = 0usize;
    for line in lines {
        if line.contains("INFO") && line.contains("rendu lancé") {
            let id = render_field(line).ok_or("« rendu lancé » sans champ render=")?;
            if let Some(other) = running {
                return Err(format!(
                    "le rendu {id} a lancé son processus pendant que {other} tournait :\n{lines:#?}"
                )
                .into());
            }
            running = Some(id);
            launched += 1;
        }
        if line.contains("INFO") && line.contains("ffmpeg terminé") {
            let id = render_field(line).ok_or("« ffmpeg terminé » sans champ render=")?;
            assert_eq!(
                running.as_ref(),
                Some(&id),
                "un rendu a fini sans avoir été lancé"
            );
            running = None;
        }
    }
    assert_eq!(
        launched, RENDERS,
        "chacun des rendus soumis devait lancer un processus, à son tour"
    );
    Ok(())
}

/// Soumet les rendus du critère et rend leurs noms, dans l'ordre.
///
/// Le premier part aussitôt et tient le seul fil ; viennent ensuite
/// [`SKIPPED`] tâches soumises puis annulées, que ce fil pris ne prendra
/// pas — aucun processus n'en naît, et le journal n'en porte aucune
/// ligne. Sans elles, les trois rendus se nommeraient 1, 2, 3, soit
/// exactement ce qu'écrirait un compteur tenu par l'adaptateur, celui
/// que SV-080 lui a retiré : l'assertion des identifiants passerait alors
/// sur une coïncidence de valeurs initiales, et ne garderait plus rien.
fn submit_the_renders(
    queue: &RenderQueue,
    binaries: &FfmpegBinaries,
    dir: &Path,
    family: &str,
) -> Result<Vec<RenderId>, Box<dyn StdError>> {
    let mut ids = vec![queue.submit(multitrack::job(binaries, &dir.join("0.mp4"), family)?)];
    for n in 0..SKIPPED {
        let job = multitrack::job(binaries, &dir.join(format!("ignore-{n}.mp4")), family)?;
        let id = queue.submit(job);
        assert!(
            matches!(queue.cancel(id), Some(RenderStatus::Cancelled)),
            "le rendu {id:?} avait déjà démarré : l'espace n'est pas décalé comme prévu"
        );
    }
    for n in 1..RENDERS {
        let job = multitrack::job(binaries, &dir.join(format!("{n}.mp4")), family)?;
        ids.push(queue.submit(job));
    }
    Ok(ids)
}

#[test]
fn with_one_worker_the_second_render_has_no_process_while_the_first_runs() -> TestResult {
    let Some(binaries) = common::ffmpeg("file de rendu")? else {
        return Ok(());
    };
    let Some(family) = multitrack::installed_family()? else {
        eprintln!("file de rendu : aucune police connue sur ce poste, non joué");
        return Ok(());
    };
    let journal = Journal::global("svarog_render=info")?;
    let dir = common::temp_dir("file")?;

    let runtime = common::runtime()?;
    let renderer = Arc::new(runtime.block_on(FfmpegRenderer::new(
        binaries.clone(),
        runtime.handle().clone(),
        ProxyPolicy::default().max_height,
    )));
    let one = NonZeroUsize::new(1).ok_or("une file a au moins un fil")?;
    let queue = RenderQueue::new(renderer, one)?;

    let ids = submit_the_renders(&queue, &binaries, &dir, &family)?;
    for (id, status) in ids.iter().zip(settled(&queue, &ids)?) {
        assert!(
            matches!(status, RenderStatus::Done(_)),
            "le rendu {id:?} n'a pas abouti : {status:?}"
        );
    }
    let lines = journal.lines();
    assert_one_process_at_a_time(&lines)?;
    // Un seul espace d'identifiants : le journal nomme les rendus que la
    // file a nommés, dans l'ordre où elle les a lancés. C'est ce qui rend
    // l'appariement ci-dessus immédiat, et ce que l'agent MCP recevra.
    // Les trois valeurs attendues ne sont plus 1, 2, 3 : un compteur
    // rendu à l'adaptateur se verrait ici.
    let submitted: Vec<String> = ids
        .iter()
        .map(serde_json::to_string)
        .collect::<Result<_, _>>()?;
    assert_eq!(
        launched_ids(&lines)?,
        submitted,
        "le journal ne nomme pas les rendus que la file a nommés"
    );

    // Le dossier ne s'efface qu'après des rendus vérifiés : un échec le
    // laisse à inspecter.
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}
