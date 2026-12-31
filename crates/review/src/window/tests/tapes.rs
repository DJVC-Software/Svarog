//! Le lecteur des épreuves de la fenêtre (SV-366, SV-481) : il note
//! chaque lecture et sa façon de lire, fabrique ses images le long du
//! chemin qu'on lui donne, et compte celles qu'on a arrêtées.

use std::io;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc;
use std::sync::{Arc, Mutex, PoisonError};

use svarog_timeline::{FrameRate, Timecode};

use crate::domain::{Reel, Route, Shot};
use crate::window::{Course, Feed, Player, Ranked, Tape};

/// Combien d'images le lecteur de l'épreuve décode.
const STILLS: i64 = 200;

/// Le lecteur de l'épreuve : il note chaque lecture, en fabrique les
/// images, et compte celles qu'on a arrêtées.
#[derive(Debug, Default)]
pub(super) struct Tapes {
    plays: Mutex<Vec<(String, Timecode)>>,
    courses: Mutex<Vec<Course>>,
    stopped: Arc<AtomicUsize>,
}

/// Ce qui tient une lecture de l'épreuve : sa chute la compte arrêtée.
/// Son horizon est le premier rang de son chemin dont le morceau n'est
/// pas prêt, comme si chacun s'ouvrait dès qu'il l'est.
struct Stop {
    stopped: Arc<AtomicUsize>,
    route: Route,
    rate: FrameRate,
    horizon: Mutex<Option<Timecode>>,
}

impl Drop for Stop {
    fn drop(&mut self) {
        self.stopped.fetch_add(1, Ordering::SeqCst);
    }
}

impl Tape for Stop {
    fn ready(&self, reel: &Reel) {
        let opened = opened(reel, &self.route, self.rate);
        *self.horizon.lock().unwrap_or_else(PoisonError::into_inner) = opened;
    }

    fn horizon(&self) -> Option<Timecode> {
        *self.horizon.lock().unwrap_or_else(PoisonError::into_inner)
    }
}

/// Le premier rang de `route`, en chemin parcouru, dont le morceau de
/// `reel` n'est pas prêt ; `None` s'ils le sont tous jusqu'au bout, ou
/// sur les mille premiers rangs d'une boucle.
fn opened(reel: &Reel, route: &Route, rate: FrameRate) -> Option<Timecode> {
    for step in 0..1_000 {
        let at = Timecode::from_frames(route.unit(step)?, rate).ok()?;
        let piece = reel.pieces.get(reel.piece_at(at)?)?;
        if !piece.ready {
            return Timecode::from_frames(step, rate).ok();
        }
    }
    None
}

impl Player for Tapes {
    fn play(&self, reel: &Reel, from: Timecode, course: Course) -> io::Result<Feed> {
        let mut plays = self.plays.lock().unwrap_or_else(PoisonError::into_inner);
        let source = reel.sources.first().and_then(|source| source.file.clone());
        plays.push((source.unwrap_or_default(), from));
        self.courses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(course);
        let route = course
            .frames(reel, from)
            .ok_or_else(|| io::Error::other("chemin"))?;
        let (sender, stills) = mpsc::channel();
        let speed = usize::from(course.shuttle.speed());
        for step in (0..STILLS).step_by(speed) {
            let Some(unit) = route.unit(step) else {
                break;
            };
            let at = Timecode::from_frames(unit, course.rate).map_err(io::Error::other)?;
            let shade = u8::try_from(step % 256).unwrap_or(0);
            let rgba = vec![shade; 2 * 2 * 4];
            let shot = Shot {
                at,
                width: 2,
                height: 2,
                rgba,
            };
            let _ = sender.send(Ranked { step, shot });
        }
        let stop = Stop {
            stopped: Arc::clone(&self.stopped),
            route,
            rate: course.rate,
            horizon: Mutex::new(opened(reel, &route, course.rate)),
        };
        Ok(Feed::new(stills, Box::new(stop)))
    }
}

impl Tapes {
    /// Chaque lecture lancée : sa première source, et l'instant d'où.
    pub(super) fn plays(&self) -> Vec<(String, Timecode)> {
        self.plays
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Comment chaque lecture lancée lisait (SV-481).
    pub(super) fn courses(&self) -> Vec<Course> {
        self.courses
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Combien de lectures se sont arrêtées.
    pub(super) fn stopped(&self) -> usize {
        self.stopped.load(Ordering::SeqCst)
    }
}
