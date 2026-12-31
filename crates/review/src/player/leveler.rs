//! Ce qui tient le gain du master pendant une lecture (SV-475) : la
//! mesure du mix en direct, faite sur son fil, et le gain qu'elle rend.
//!
//! **Hors du fil de la fenêtre** : mesurer un épisode de trois minutes
//! lit plus de huit millions d'échantillons, ce qu'une image ne peut pas
//! attendre. Le mix d'avant joue au gain d'avant le temps de la mesure,
//! puis le gain neuf s'entend au bloc qui suit.
//!
//! **Une mesure par montage** : le mix se refait à chaque geste, et pour
//! le gain neuf lui-même ; il ne se remesure que si ce qu'il mixe a
//! changé depuis la dernière mesure — la scène, ou la tige.

use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::thread;

use super::loudness;
use super::mix::Mix;
use crate::domain::Scene;

/// Ce qu'une mesure a lu : la scène et le fichier de la tige.
pub(super) type Key = (Scene, Option<String>);

/// Le gain du master, et la mesure en cours.
#[derive(Default)]
pub(super) struct Leveler {
    /// Le gain posé, en centièmes de dB.
    pub(super) gain: i32,
    /// La mesure en cours : ce qu'elle lit, et d'où viendra son gain.
    measuring: Option<(Key, Receiver<i32>)>,
    /// Ce que la dernière mesure finie a lu.
    measured: Option<Key>,
}

impl Leveler {
    /// Le gain d'une mesure finie, pris : vrai s'il a changé.
    pub(super) fn poll(&mut self) -> bool {
        let Some((_, done)) = &self.measuring else {
            return false;
        };
        let Ok(gain) = done.try_recv() else {
            return false;
        };
        self.measured = self.measuring.take().map(|(key, _)| key);
        let changed = gain != self.gain;
        self.gain = gain;
        changed
    }

    /// `mix`, de `frames` échantillons, mesuré sur son fil s'il a changé
    /// depuis la dernière mesure et qu'aucune ne tourne, sous la cible
    /// `target` en dixièmes de LUFS ; sans cible, le gain revient à zéro.
    pub(super) fn want(
        &mut self,
        key: Key,
        mix: &Arc<Mix>,
        (frames, target): (usize, Option<i32>),
    ) {
        let Some(target) = target else {
            self.gain = 0;
            self.measured = None;
            return;
        };
        if self.measuring.is_some() || self.measured.as_ref() == Some(&key) {
            return;
        }
        let (send, done) = channel();
        let mix = Arc::clone(mix);
        thread::spawn(move || {
            // La lecture a pu finir : personne n'attend plus ce gain.
            let _ = send.send(loudness::gain(&mix, frames, target));
        });
        self.measuring = Some((key, done));
    }
}
