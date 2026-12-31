//! La fenêtre qui suit l'agent sur le serveur partagé (`contention.rs`,
//! SV-276) : le vrai client de `svarog-review` (`attach_http`) et son vrai
//! modèle ([`Review`]), menés sans fenêtre sur un fil à lui, au rythme que
//! l'attache partagée donne ([`Link::pace`]) et sur l'horloge réelle. Il
//! s'abonne par la lecture de l'attache, relit sur notification et se
//! réabonne au repli, comme la fenêtre (`crates/review/src/window.rs`) ;
//! il compte ses relectures.
//!
//! Ce que la fenêtre y ajoute, le dessin de chaque image, ne passe par
//! aucun appel au serveur, et le banc ne le mesure pas.

use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver};
use std::thread::{self, JoinHandle};
use std::time::{Duration, Instant};

use svarog_review::{Call, Delivery, HttpServer, Link, Pace, Review, ServerUrl, attach_http};

use super::{Bell, Bounded, Outcome, PATIENCE};

/// Ce que le fil attend au plus entre deux regards à l'arrêt demandé.
const LOOK: Duration = Duration::from_millis(100);

/// Ce que la fenêtre a fait pendant qu'elle suivait.
#[derive(Debug, Default)]
pub struct Tally {
    /// Les relectures parties sur notification.
    pub rereads: usize,
    /// Les replis partis faute de nouvelle.
    pub fallbacks: usize,
    /// Les lectures qui ont rendu une scène.
    pub read: usize,
    /// Le code de chaque autre réponse.
    pub failed: Vec<String>,
}

/// La fenêtre qui suit, sur un fil à elle.
pub struct Following {
    stop: Arc<AtomicBool>,
    thread: JoinHandle<Result<Tally, String>>,
}

impl Following {
    /// La fenêtre jointe à `url` sur `runtime`, puis lancée.
    pub fn start(url: &str, runtime: &Bounded) -> Outcome<Self> {
        let server = HttpServer {
            url: ServerUrl::parse(url)?,
            token: None,
            project: None,
            patience: PATIENCE,
        };
        let (bell, rings) = mpsc::channel();
        let link = attach_http(runtime.runtime()?.handle(), server, Bell(bell))?;
        let pace = link.pace().ok_or("attache partagée sans rythme")?;
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = Arc::clone(&stop);
        let thread = thread::spawn(move || follow(link, &rings, pace, &stopping));
        Ok(Self { stop, thread })
    }

    /// Arrête la fenêtre, et rend ce qu'elle a fait.
    pub fn stop(self) -> Outcome<Tally> {
        self.stop.store(true, Ordering::Relaxed);
        let tally = self.thread.join().map_err(|_| "fil de la fenêtre perdu")?;
        Ok(tally?)
    }
}

/// Ce que la fenêtre fait à chaque image, jusqu'à `stop` : les réponses
/// remises au modèle, la relecture ou le repli qu'il fait partir, puis
/// l'attente du prochain réveil ou de son échéance.
fn follow(
    mut link: Link,
    rings: &Receiver<()>,
    pace: Pace,
    stop: &AtomicBool,
) -> Result<Tally, String> {
    let origin = Instant::now();
    let mut review = Review::new();
    let mut tally = Tally::default();
    while !stop.load(Ordering::Relaxed) {
        while let Some(delivery) = link.try_recv() {
            tally.answered(&delivery)?;
            if let Ok(Some(call)) = review.deliver(delivery) {
                link.send(call);
            }
        }
        if let Some(call) = review.follow(origin.elapsed(), pace, false) {
            tally.started(&call);
            link.send(call);
        }
        let due = review
            .due(pace)
            .and_then(|due| due.checked_sub(origin.elapsed()));
        // Un réveil manqué n'est qu'une image plus tard.
        let _ = rings.recv_timeout(due.map_or(LOOK, |due| due.min(LOOK)));
    }
    Ok(tally)
}

impl Tally {
    /// Compte la relecture ou le repli qui part.
    fn started(&mut self, call: &Call) {
        match call {
            Call::Reread => self.rereads += 1,
            Call::Fallback => self.fallbacks += 1,
            _ => {}
        }
    }

    /// Compte la réponse d'une lecture ; une perte arrête le banc.
    fn answered(&mut self, delivery: &Delivery) -> Result<(), String> {
        match delivery {
            Delivery::Read { .. } => self.read += 1,
            Delivery::Refused(refusal) => self.failed.push(refusal.code.clone()),
            Delivery::Lost | Delivery::Unexpected => {
                return Err(format!("fenêtre : {delivery:?}"));
            }
            _ => {}
        }
        Ok(())
    }
}
