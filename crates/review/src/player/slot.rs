//! Ce que la fenêtre passe au fil du mix (SV-469) : le mix à jouer, par
//! un échange de version, et l'horloge de ce qui s'entend.
//!
//! **Aucun verrou n'est tenu pendant le mix** : la fenêtre pose un mix
//! neuf sous un verrou bref et monte la version ; le fil du mix lit la
//! version à chaque bloc, d'une lecture atomique, et ne prend le verrou
//! que lorsqu'elle a bougé, le temps de copier un compte de références.
//! Le mix qu'il lâche alors, la fenêtre le tient encore (`running.rs`) :
//! sa libération n'a pas lieu dans la boucle.
//!
//! **L'horloge maîtresse est le son** : l'instant entendu est celui des
//! échantillons écrits au haut-parleur, moins ce qui attend encore d'être
//! joué. Le fil du mix écrit au rythme de l'horloge du poste, depuis
//! l'instant où le haut-parleur s'est dit prêt (son ancre) : l'entendu
//! est cette ancre avancée du temps écoulé, jamais au-delà de ce qui est
//! écrit. Quand le mix s'arrête — l'image attend un morceau —, l'entendu
//! le rattrape et s'y tient ; l'image le suit.

use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use super::mix::Mix;
use crate::domain::RATE;

/// Le mix posé, et sa version.
#[derive(Debug, Default)]
pub(super) struct Slot {
    version: AtomicU64,
    mix: Mutex<Arc<Mix>>,
}

impl Slot {
    /// `mix` posé à la place du précédent.
    pub(super) fn publish(&self, mix: Arc<Mix>) {
        *self.mix.lock().unwrap_or_else(PoisonError::into_inner) = mix;
        self.version.fetch_add(1, Ordering::Release);
    }

    /// Un mix est-il posé ?
    pub(super) fn posed(&self) -> bool {
        self.version.load(Ordering::Acquire) > 0
    }

    /// `held` remplacé par le mix posé s'il est plus neuf que la version
    /// `seen`, qui le devient.
    pub(super) fn refresh(&self, seen: &mut u64, held: &mut Arc<Mix>) {
        let version = self.version.load(Ordering::Acquire);
        if version == *seen {
            return;
        }
        let posed = self.mix.lock().unwrap_or_else(PoisonError::into_inner);
        *held = Arc::clone(&posed);
        *seen = version;
    }
}

/// L'horloge de ce qui s'entend, en échantillons depuis l'instant d'où la
/// lecture part.
#[derive(Debug, Default)]
pub(super) struct Clock {
    /// Les échantillons écrits au haut-parleur.
    written: AtomicU64,
    /// L'instant de l'ancre et l'entendu qu'elle pose ; `None` tant que
    /// le haut-parleur ne s'est pas dit prêt.
    anchor: Mutex<Option<(Instant, u64)>>,
}

impl Clock {
    /// L'entendu à l'instant `now`.
    pub(super) fn heard(&self, now: Instant) -> u64 {
        let anchor = *self.anchor.lock().unwrap_or_else(PoisonError::into_inner);
        let Some((at, frames)) = anchor else {
            return 0;
        };
        let elapsed = now.saturating_duration_since(at).as_micros();
        let advanced = elapsed * u128::from(RATE.unsigned_abs()) / 1_000_000;
        let paced = u128::from(frames) + advanced;
        let written = self.written.load(Ordering::Acquire);
        u64::try_from(paced).unwrap_or(u64::MAX).min(written)
    }

    /// L'ancre posée à `now`, sur ce qui s'entend alors ; rend l'entendu.
    pub(super) fn anchor(&self, now: Instant) -> u64 {
        let heard = self.heard(now);
        *self.anchor.lock().unwrap_or_else(PoisonError::into_inner) = Some((now, heard));
        heard
    }

    /// `frames` échantillons de plus écrits.
    pub(super) fn wrote(&self, frames: u64) {
        self.written.fetch_add(frames, Ordering::AcqRel);
    }

    /// Les échantillons écrits.
    pub(super) fn written(&self) -> u64 {
        self.written.load(Ordering::Acquire)
    }
}
