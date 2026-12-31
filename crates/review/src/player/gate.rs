//! Ce que les fils d'une lecture partagent (SV-454) : le montage lu, à
//! l'avancement de ses rendus que la fenêtre passe, l'horizon de l'image,
//! et la fin de la lecture.
//!
//! **Un verrou et une condition** : chaque fil attend ce qu'il lui faut —
//! un morceau prêt, le son prêt, un horizon plus loin — et chaque
//! changement les réveille tous. La fin de la lecture en est un : aucun
//! fil n'attend plus après elle.

use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};

use crate::domain::Reel;

/// L'horizon d'une image ouverte jusqu'au bout de son chemin.
pub(super) const OPEN: i64 = i64::MAX;

/// L'état partagé d'une lecture.
#[derive(Debug)]
pub(super) struct State {
    /// Le montage lu, tel que la fenêtre l'a passé en dernier.
    pub(super) reel: Reel,
    /// Le rang, en trames du chemin de la lecture, jusqu'où l'image est
    /// ouverte : la fin du dernier tronçon dont une image est décodée ;
    /// [`OPEN`] une fois le dernier du chemin ouvert.
    pub(super) horizon: i64,
    /// La lecture est finie.
    pub(super) closed: bool,
}

/// L'état partagé, et ce qui réveille ceux qui l'attendent.
#[derive(Debug)]
pub(super) struct Gate {
    state: Mutex<State>,
    changed: Condvar,
}

impl Gate {
    /// La lecture de `reel` : rien n'est encore ouvert.
    pub(super) fn new(reel: &Reel) -> Self {
        Self {
            state: Mutex::new(State {
                reel: reel.clone(),
                horizon: 0,
                closed: false,
            }),
            changed: Condvar::new(),
        }
    }

    /// L'état changé par `change`, et ceux qui l'attendent réveillés.
    pub(super) fn change(&self, change: impl FnOnce(&mut State)) {
        change(&mut self.lock());
        self.changed.notify_all();
    }

    /// Ce que `look` lit de l'état, sans attendre.
    pub(super) fn peek<T>(&self, look: impl FnOnce(&State) -> T) -> T {
        look(&self.lock())
    }

    /// Ce que `look` trouve dans l'état, attendu jusqu'à ce qu'il le
    /// trouve ; `None` si la lecture finit avant.
    pub(super) fn wait<T>(&self, mut look: impl FnMut(&State) -> Option<T>) -> Option<T> {
        let mut state = self.lock();
        loop {
            if state.closed {
                return None;
            }
            if let Some(found) = look(&state) {
                return Some(found);
            }
            state = self
                .changed
                .wait(state)
                .unwrap_or_else(PoisonError::into_inner);
        }
    }

    /// L'état, verrou empoisonné repris : chaque section critique est une
    /// lecture ou une écriture de champ, rien n'y reste à moitié.
    fn lock(&self) -> MutexGuard<'_, State> {
        self.state.lock().unwrap_or_else(PoisonError::into_inner)
    }
}
