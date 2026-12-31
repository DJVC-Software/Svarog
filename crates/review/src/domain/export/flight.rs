//! L'appel d'export en vol (SV-352) : le lancement, le suivi à son rythme,
//! l'arrêt, et ce que chaque réponse fait de l'export.
//!
//! **Un appel à la fois.** Le lancement, chaque suivi et l'arrêt attendent
//! la réponse de celui qui vole ; seul l'arrêt se retient pendant un vol,
//! pour partir à sa réponse (en-tête de `export.rs`).
//!
//! **Le rythme se compte depuis la réponse**, et non depuis le départ :
//! un suivi qui durerait plus que [`SPACING`], sur un serveur chargé,
//! serait sinon suivi sans pause d'un autre. Le modèle n'a pas d'horloge :
//! la réponse se date à la première image qui la voit, et la fenêtre
//! demande l'image où le suivi suivant partira ([`Review::track_due`]),
//! une fenêtre immobile ne se redessinant pas.

use std::mem;
use std::time::Duration;

use super::{Export, Exported, Order, Rendering, Report};
use crate::domain::{Call, Delivery, Phase, Review, Said};

/// Ce qui sépare la réponse d'un suivi du suivant : deux par seconde au
/// plus. Une barre d'avancement n'en demande pas davantage, et chaque
/// suivi passe par la file de la fenêtre, devant le geste qui viendrait.
const SPACING: Duration = Duration::from_millis(500);

impl Export {
    /// Les pistes séparées du dernier lancement (SV-484), vides s'il n'en
    /// demandait pas.
    #[must_use]
    pub fn stems(&self) -> &[String] {
        &self.stems
    }

    /// La couverture que le dernier lancement a écrite (SV-488), s'il en
    /// demandait une.
    #[must_use]
    pub const fn cover(&self) -> Option<&String> {
        self.cover.as_ref()
    }

    /// `order` lancé : l'appel à envoyer, `None` tant qu'un appel d'export
    /// vole ou qu'un rendu n'a pas d'issue.
    pub(in crate::domain) fn launch(&mut self, order: Order) -> Option<Call> {
        if self.flying || self.rendering.ongoing() {
            return None;
        }
        *self = Self {
            rendering: Rendering::Starting,
            output: Some(order.output.clone()),
            flying: true,
            ..Self::new()
        };
        Some(Call::Export(order))
    }

    /// L'arrêt demandé : l'appel à envoyer, ou rien s'il attend la réponse
    /// de l'appel en vol, ou si le rendu n'a rien à arrêter.
    ///
    /// Demandé pendant un vol, il se montre aussitôt : le premier
    /// `render_start` peut sonder ffmpeg plusieurs secondes, et un clic qui
    /// ne changerait rien à l'écran d'ici là laisserait `Annuler` offert.
    pub(in crate::domain) fn halt(&mut self) -> Option<Call> {
        if !self.rendering.ongoing() || self.rendering == Rendering::Halting {
            return None;
        }
        self.rendering = Rendering::Halting;
        if self.flying {
            self.halt = true;
            return None;
        }
        self.cancel()
    }

    /// `render_cancel` sur le rendu en file, qu'aucun appel d'export
    /// n'attend plus.
    fn cancel(&mut self) -> Option<Call> {
        let id = self.id.clone()?;
        self.flying = true;
        Some(Call::Halt(id))
    }

    /// La réponse de l'appel en vol, et l'arrêt demandé pendant son vol
    /// s'il reste un rendu à arrêter ; rendue telle quelle si rien ne vole.
    fn land(
        &mut self,
        answer: Result<Exported, Said>,
    ) -> Result<Option<Call>, Result<Exported, Said>> {
        if !self.flying {
            return Err(answer);
        }
        self.flying = false;
        self.landed = true;
        match answer {
            Ok(Exported::Started(id, launched)) => {
                self.id = Some(id);
                self.warnings = launched.warnings;
                self.stems = launched.stems;
                self.cover = launched.cover;
                self.report(Report::Queued);
            }
            Ok(Exported::Reported(report)) => self.report(report),
            Err(said) => self.rendering = Rendering::Failed(said),
        }
        if !self.rendering.ongoing() {
            self.id = None;
        }
        let halted = mem::take(&mut self.halt) && self.rendering == Rendering::Halting;
        Ok(if halted { self.cancel() } else { None })
    }

    /// Ce que dit un rendu : un arrêt demandé reste demandé tant que le
    /// rendu n'a pas son état final.
    fn report(&mut self, report: Report) {
        let halting = self.rendering == Rendering::Halting;
        self.rendering = match report {
            Report::Queued | Report::Running(_) if halting => Rendering::Halting,
            Report::Queued => Rendering::Queued,
            Report::Running(percent) => Rendering::Running(percent),
            Report::Done(duration) => Rendering::Done(duration),
            Report::Failed(refusal) => Rendering::Failed(Said::Refused(refusal)),
            Report::Cancelled => Rendering::Cancelled,
        };
    }

    /// Le suivi à l'instant `now` : l'appel à envoyer s'il est dû.
    fn track(&mut self, now: Duration) -> Option<Call> {
        if mem::take(&mut self.landed) {
            self.answered_at = Some(now);
        }
        if now < self.due()? {
            return None;
        }
        let id = self.id.clone()?;
        self.flying = true;
        Some(Call::Track(id))
    }

    /// L'instant du prochain suivi ; `None` tant qu'un appel vole, ou qu'il
    /// n'y a rien à suivre.
    fn due(&self) -> Option<Duration> {
        if self.flying || self.landed || self.id.is_none() {
            return None;
        }
        self.answered_at.map(|at| at.saturating_add(SPACING))
    }
}

impl Review {
    /// Le suivi de l'export à l'instant `now` de l'horloge de la fenêtre :
    /// rend `render_status` à envoyer, une demi-seconde au plus tôt après
    /// la réponse de l'appel d'export précédent ; `None` sans rendu à
    /// suivre, tant qu'un appel d'export vole, avant l'heure, ou sans scène
    /// montrée — un serveur perdu n'a plus de rendu à dire.
    #[must_use]
    pub fn track(&mut self, now: Duration) -> Option<Call> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        self.export.track(now)
    }

    /// L'instant où [`Review::track`] aura un suivi à rendre, si rien
    /// n'arrive d'ici là ; `None` sans rendu à suivre.
    #[must_use]
    pub fn track_due(&self) -> Option<Duration> {
        if !matches!(self.phase, Phase::Attached(_)) {
            return None;
        }
        self.export.due()
    }

    /// La réponse d'un appel d'export, et l'arrêt qu'elle fait partir ;
    /// rendue telle quelle si aucun appel d'export ne vole.
    pub(in crate::domain) fn exported(
        &mut self,
        answer: Result<Exported, Said>,
    ) -> Result<Option<Call>, Box<Delivery>> {
        self.export
            .land(answer)
            .map_err(|answer| Box::new(Delivery::Exported(answer)))
    }
}
