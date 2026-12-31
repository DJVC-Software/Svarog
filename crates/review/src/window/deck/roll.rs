//! Une lecture en cours, et son horloge (SV-366, SV-454, SV-469, SV-481).
//!
//! **L'horloge est le son** quand le lecteur en joue un
//! ([`Tape::clock`](super::Tape::clock)) : le chemin parcouru est celui
//! qui s'entend, et l'image le suit. Sans son, c'est celle d'egui
//! (`pace.rs`) : le chemin avance du temps écoulé entre deux images, fois
//! la vitesse. Le moniteur montre la dernière image décodée dont le rang
//! ne dépasse pas celui de l'horloge. Un décodage en retard montre une
//! image en retard, jamais une avance.
//!
//! **Le rang mène à l'instant** par le chemin de la lecture
//! ([`Route`]) : en avant, en arrière, en boucle, la tête de lecture se
//! pose sur la trame que le rang lit, et la lecture finit quand le chemin
//! n'en a plus.
//!
//! **Elle s'arrête à l'horizon du lecteur** ([`Tape::horizon`](super::Tape::horizon)) :
//! au-delà du dernier tronçon ouvert, rien n'est décodé, et le lecteur
//! retient le son au même rang. L'horloge reste alors sur la dernière
//! image, la tête de lecture avec elle, et repart d'elle-même quand le
//! tronçon suivant s'ouvre : ni trou noir, ni image et son décalés. Le
//! moniteur dit quand c'est un morceau encore en rendu qui manque.

use std::time::Duration;

use svarog_timeline::Timecode;

use super::{Course, Feed, Ranked};
use crate::domain::{Reel, Route, Scene, Shot};

/// Une lecture en cours.
#[derive(Debug)]
pub(super) struct Roll {
    feed: Feed,
    /// Le montage lu, à l'avancement que le lecteur connaît.
    pub(super) reel: Reel,
    /// Comment elle lit.
    pub(super) course: Course,
    /// Son chemin, en trames.
    route: Route,
    /// Les microsecondes de l'horloge de la fenêtre lues depuis le départ.
    played: i64,
    /// L'instant de l'horloge à la dernière avancée.
    last: Duration,
    /// La tête de lecture que la lecture a posée : une autre est celle de
    /// la main.
    pub(super) steered: Timecode,
    /// L'image montrée.
    pub(super) shown: Option<Shot>,
    /// L'image tirée de la file, trop tôt pour être montrée.
    early: Option<Ranked>,
    /// L'instant du morceau que la lecture attend, à l'horizon.
    pub(super) waiting: Option<Timecode>,
}

impl Roll {
    /// La lecture de `feed`, partie de `from` dans `reel` comme `course`
    /// le dit, à l'instant `now` ; `None` si le chemin ne se compte pas.
    pub(super) fn new(
        feed: Feed,
        (reel, from): (&Reel, Timecode),
        course: Course,
        now: Duration,
    ) -> Option<Self> {
        Some(Self {
            feed,
            reel: reel.clone(),
            course,
            route: course.frames(reel, from)?,
            played: 0,
            last: now,
            steered: from,
            shown: None,
            early: None,
            waiting: None,
        })
    }

    /// Le montage lu devenu `reel`, au même montage : le lecteur apprend
    /// ce qui est prêt.
    pub(super) fn ready(&mut self, reel: &Reel) {
        self.feed.tape.ready(reel);
        self.reel = reel.clone();
    }

    /// La scène à faire entendre, passée au lecteur.
    pub(super) fn mix(&self, scene: &Scene) {
        self.feed.tape.mix(scene);
    }

    /// Où la tête de lecture se pose quand la lecture finit : au bout du
    /// montage en avant, au début en arrière.
    pub(super) const fn finish(&self) -> Timecode {
        if self.course.shuttle.backward() {
            Timecode::ZERO
        } else {
            self.reel.duration
        }
    }

    /// La lecture avancée à l'instant `now` ; faux une fois au bout.
    pub(super) fn advance(&mut self, now: Duration, rank: &mut u64) -> bool {
        let elapsed = now.saturating_sub(self.last);
        self.last = now;
        let elapsed = i64::try_from(elapsed.as_micros()).unwrap_or(i64::MAX);
        self.played = self.played.saturating_add(elapsed);
        let rate = self.course.rate;
        let run = self.feed.tape.clock().or_else(|| self.walked());
        let Some(mut step) = run.and_then(|run| run.frame_containing(rate).ok()) else {
            return false;
        };
        let horizon = self.feed.tape.horizon();
        let horizon = horizon.and_then(|run| run.frame_containing(rate).ok());
        let held = horizon.filter(|horizon| step >= *horizon);
        if let Some(horizon) = held {
            step = horizon;
            self.played = micros(Timecode::from_frames(horizon, rate).unwrap_or(Timecode::ZERO))
                / self.speed();
        }
        let Some(unit) = self.route.unit(step) else {
            return false;
        };
        let Ok(at) = Timecode::from_frames(unit, rate) else {
            return false;
        };
        self.steered = at;
        self.waiting = held.and_then(|_| self.missing(at));
        // À l'horizon, la trame de ce rang est celle du tronçon attendu :
        // seule celle d'avant se montre.
        self.show(if held.is_some() { step - 1 } else { step }, rank);
        true
    }

    /// L'instant du morceau qui montre `at`, s'il est encore en rendu.
    fn missing(&self, at: Timecode) -> Option<Timecode> {
        let piece = self.reel.pieces.get(self.reel.piece_at(at)?)?;
        (!piece.ready).then_some(piece.start)
    }

    /// La dernière image dont le rang ne dépasse pas `step` tirée de la
    /// file.
    fn show(&mut self, step: i64, rank: &mut u64) {
        loop {
            let next = self
                .early
                .take()
                .or_else(|| self.feed.stills.try_recv().ok());
            match next {
                Some(ranked) if ranked.step <= step => {
                    self.shown = Some(ranked.shot);
                    *rank += 1;
                }
                Some(ranked) => {
                    self.early = Some(ranked);
                    return;
                }
                None => return,
            }
        }
    }

    /// Le chemin parcouru à l'horloge de la fenêtre : le temps lu, fois
    /// la vitesse.
    fn walked(&self) -> Option<Timecode> {
        let run = self.played.checked_mul(self.speed())?;
        Timecode::new(run, 1_000_000).ok()
    }

    /// La vitesse de la lecture.
    fn speed(&self) -> i64 {
        i64::from(self.course.shuttle.speed())
    }
}

/// `span` en microsecondes, arrondi vers le bas.
fn micros(span: Timecode) -> i64 {
    let micros = i128::from(span.num()) * 1_000_000 / i128::from(span.den().get());
    i64::try_from(micros).unwrap_or(i64::MAX)
}
