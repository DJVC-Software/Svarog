//! Ce que la file donne à l'adaptateur pour chaque rendu : où pousser la
//! progression, et à quoi lire l'arrêt demandé.

use std::sync::Weak;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::domain::{Progress, RenderId};
use crate::port::{Cancel, ProgressSink};

use super::Shared;

/// L'arrêt demandé d'un rendu.
///
/// Un booléen atomique et non l'état de la file : le port l'interroge
/// entre deux blocs, sur le fil qui lit ffmpeg, et un gestionnaire de
/// signal l'arme (SV-172) — ni l'un ni l'autre ne doit attendre un
/// verrou.
pub(super) struct Flag(AtomicBool);

impl Flag {
    pub(super) const fn new() -> Self {
        Self(AtomicBool::new(false))
    }

    /// Demande l'arrêt ; armé une fois, il ne se désarme pas, comme le
    /// port l'exige.
    pub(super) fn arm(&self) {
        self.0.store(true, Ordering::Release);
    }
}

impl Cancel for Flag {
    fn is_cancelled(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
}

/// Le puits d'un rendu : il garde son dernier bloc dans la file.
///
/// `Weak` et non `Arc` : la tâche qui suit ffmpeg est détachée
/// (`ffmpeg.rs`) et survit à qui l'a lancée ; un puits qui tiendrait la
/// file en vie la ferait durer au-delà de son dernier propriétaire.
pub(super) struct Sink {
    shared: Weak<Shared>,
    id: RenderId,
}

impl Sink {
    pub(super) const fn new(shared: Weak<Shared>, id: RenderId) -> Self {
        Self { shared, id }
    }
}

impl ProgressSink for Sink {
    fn progress(&self, progress: Progress) {
        // Le port promet que ce fil n'attend rien : le verrou n'est pris
        // que le temps d'écrire un champ, et jamais autour d'une
        // entrée-sortie.
        if let Some(shared) = self.shared.upgrade() {
            shared.state().progress(self.id, progress);
        }
    }
}
