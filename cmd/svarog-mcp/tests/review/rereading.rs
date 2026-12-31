//! La fenêtre qui relit en boucle (`contention.rs`) : le vrai client de
//! `svarog-review` joint au serveur partagé (`attach_http`), mené sans
//! fenêtre sur un fil à lui, qui envoie [`Call::Reread`] dès que la
//! relecture précédente a répondu, et compte ce que chacune a rendu.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};

use svarog_review::{Call, Delivery, HttpServer, Link, ServerUrl, attach_http};

use super::{Bell, Bounded, Outcome, PATIENCE, next};

/// Les relectures de la fenêtre : celles qui ont lu, et le code de chaque
/// autre réponse.
#[derive(Default)]
pub struct Tally {
    pub read: usize,
    pub failed: Vec<String>,
}

/// La fenêtre qui relit en boucle, sur un fil à elle.
pub struct Rereading {
    stop: Arc<AtomicBool>,
    answered: Arc<AtomicUsize>,
    thread: JoinHandle<Result<Tally, String>>,
}

impl Rereading {
    /// La fenêtre jointe à `url` sur `runtime`, puis lancée.
    pub fn start(url: &str, runtime: &Bounded) -> Outcome<Self> {
        let server = HttpServer {
            url: ServerUrl::parse(url)?,
            token: None,
            project: None,
            patience: PATIENCE,
        };
        let (bell, rings) = mpsc::channel();
        let mut link = attach_http(runtime.runtime()?.handle(), server, Bell(bell))?;
        let ready = next(&mut link, &rings)?;
        if ready != Delivery::Ready {
            return Err(format!("attache : {ready:?}").into());
        }
        let stop = Arc::new(AtomicBool::new(false));
        let answered = Arc::new(AtomicUsize::new(0));
        let (stopping, counting) = (Arc::clone(&stop), Arc::clone(&answered));
        let thread = thread::spawn(move || reread(&mut link, &rings, &stopping, &counting));
        Ok(Self {
            stop,
            answered,
            thread,
        })
    }

    /// Les relectures répondues jusqu'ici.
    pub fn answered(&self) -> usize {
        self.answered.load(Ordering::Relaxed)
    }

    /// Arrête la boucle à la fin de la relecture en cours.
    pub fn stop(self) -> Outcome<Tally> {
        self.stop.store(true, Ordering::Relaxed);
        let tally = self.thread.join().map_err(|_| "fil de la fenêtre perdu")?;
        Ok(tally?)
    }
}

/// Une relecture, puis la suivante dès sa réponse, jusqu'à `stop` ;
/// chaque réponse comptée dans `answered`.
fn reread(
    link: &mut Link,
    rings: &Receiver<()>,
    stop: &AtomicBool,
    answered: &AtomicUsize,
) -> Result<Tally, String> {
    let mut tally = Tally::default();
    while !stop.load(Ordering::Relaxed) {
        link.send(Call::Reread);
        match next(link, rings).map_err(|error| error.to_string())? {
            Delivery::Read { .. } => tally.read += 1,
            Delivery::Refused(refusal) => tally.failed.push(refusal.code),
            // Deux rangs sous chaque reprise d'une lecture par pages :
            // « projet modifié » (`client/read.rs` de svarog-review).
            Delivery::Moved => tally.failed.push("moved".to_owned()),
            other => return Err(format!("relecture : {other:?}")),
        }
        answered.fetch_add(1, Ordering::Relaxed);
    }
    Ok(tally)
}
