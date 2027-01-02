//! L'appel de lecture en vol (SV-366) : la demande, son suivi tant que le
//! montage se rend, l'arrêt, et ce que chaque réponse fait de la lecture.
//!
//! **La lecture part dès qu'elle peut** (SV-454) : une réponse où le son
//! et le morceau de l'instant de départ sont finis la lance, le reste se
//! rendant encore. Le suivi continue pendant qu'elle avance, jusqu'à ce
//! que tout soit rendu, chaque réponse remplaçant le montage lu : la
//! fenêtre y voit les morceaux devenus prêts.
//!
//! **Un appel à la fois.** Une demande faite pendant un vol ne part pas :
//! la réponse qui arrive la sert, la lecture demandée étant celle du même
//! projet. Un arrêt pendant un vol ne retient rien : la réponse qui arrive
//! est alors lue, et jetée.
//!
//! **Une scène changée redemande la lecture** (SV-469) : le son se mixe
//! dans la fenêtre, mais un média neuf veut sa source, un clip qui ne se
//! mixe pas une tige neuve, une image retouchée ses morceaux. Le suivi
//! part au plus tôt, au même rythme ; le son, lui, a déjà changé.
//!
//! **Le rythme se compte depuis la réponse**, comme le suivi d'un export
//! (`export/flight.rs`) : la réponse se date à la première image qui la
//! voit. Un cinquième de seconde et non la demi-seconde d'un export : la
//! lecture attend la réponse qui dit son morceau prêt, et l'appel ne
//! rend rien quand rien n'a changé.

use std::mem;
use std::time::Duration;

use svarog_timeline::Timecode;

use super::{Playback, Played, Reading};
use crate::domain::{Call, Delivery, Phase, Review, Said};

/// Ce qui sépare la réponse d'un suivi du suivant : cinq par seconde au
/// plus.
const SPACING: Duration = Duration::from_millis(200);

impl Playback {
    /// La lecture demandée depuis `from` : l'appel à envoyer, `None` si une
    /// lecture est déjà demandée ou qu'un appel vole.
    fn start(&mut self, from: Timecode) -> Option<Call> {
        if self.on() {
            return None;
        }
        self.reading = Reading::Preparing(None);
        self.from = from;
        if self.flying {
            return None;
        }
        self.flying = true;
        Some(Call::Play(from, self.served.clone(), self.block.clone()))
    }

    /// La réponse de l'appel en vol, rendue telle quelle, en boîte, si
    /// rien ne vole ; elle ne change rien à une lecture arrêtée pendant son
    /// vol.
    fn land(&mut self, answer: Result<Played, Said>) -> Result<(), Box<Result<Played, Said>>> {
        if !self.flying {
            return Err(Box::new(answer));
        }
        self.flying = false;
        self.landed = true;
        match (&mut self.reading, answer) {
            (Reading::Stopped | Reading::Failed(_), _) => {}
            (Reading::Preparing(_) | Reading::Rolling { .. }, Err(said)) => {
                self.reading = Reading::Failed(said);
            }
            (Reading::Rolling { reel, .. }, Ok(played)) => *reel = played.reel,
            (Reading::Preparing(_), Ok(played)) if played.reel.readable(self.from) => {
                self.reading = Reading::Rolling {
                    reel: played.reel,
                    from: self.from,
                };
            }
            (Reading::Preparing(_), Ok(played)) => {
                self.reading = Reading::Preparing(played.percent);
            }
        }
        Ok(())
    }

    /// La scène a changé : la lecture en cours ou demandée se redemande.
    pub(in crate::domain) const fn touched(&mut self) {
        self.touched = self.on();
    }

    /// Le suivi à l'instant `now` : l'appel à envoyer s'il est dû.
    fn spool(&mut self, now: Duration) -> Option<Call> {
        if mem::take(&mut self.landed) {
            self.answered_at = Some(now);
        }
        if now < self.due()? {
            return None;
        }
        self.flying = true;
        self.touched = false;
        Some(Call::Play(
            self.from,
            self.served.clone(),
            self.block.clone(),
        ))
    }

    /// L'instant du prochain suivi ; `None` tant qu'un appel vole, ou que
    /// rien ne se rend.
    fn due(&self) -> Option<Duration> {
        let rendering = match &self.reading {
            Reading::Preparing(_) => true,
            Reading::Rolling { reel, .. } => self.touched || !reel.complete(),
            Reading::Stopped | Reading::Failed(_) => false,
        };
        if self.flying || self.landed || !rendering {
            return None;
        }
        self.answered_at.map(|at| at.saturating_add(SPACING))
    }
}

impl Review {
    /// Espace sur une scène montrée : la lecture demandée depuis `from`, ou
    /// arrêtée si elle l'était déjà. Rend l'appel à envoyer, `None` sans
    /// scène, à l'arrêt, ou tant qu'un appel de lecture vole.
    #[must_use]
    pub fn toggle(&mut self, from: Timecode) -> Option<Call> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        if self.playback.on() {
            self.stop();
            return None;
        }
        self.playback.start(from)
    }

    /// La lecture arrêtée : par Espace, par la tête de lecture déplacée, ou
    /// par le lecteur arrivé au bout.
    pub fn stop(&mut self) {
        self.playback.reading = Reading::Stopped;
    }

    /// Le suivi du rendu à l'instant `now` de l'horloge de la fenêtre : rend
    /// l'op `play` à redemander, une demi-seconde au plus tôt après la
    /// réponse précédente ; `None` sans rendu à suivre, ou sans scène.
    #[must_use]
    pub fn spool(&mut self, now: Duration) -> Option<Call> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        self.playback.spool(now)
    }

    /// L'instant où [`Review::spool`] aura un suivi à rendre, si rien
    /// n'arrive d'ici là.
    #[must_use]
    pub fn spool_due(&self) -> Option<Duration> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        self.playback.due()
    }

    /// La réponse d'un appel de lecture ; rendue telle quelle si aucun ne
    /// vole.
    pub(in crate::domain) fn played(
        &mut self,
        answer: Result<Played, Said>,
    ) -> Result<(), Box<Delivery>> {
        self.playback
            .land(answer)
            .map_err(|answer| Box::new(Delivery::Played(*answer)))
    }
}
