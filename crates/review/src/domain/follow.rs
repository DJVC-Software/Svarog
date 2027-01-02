//! Ce que la fenêtre relit d'elle-même sur le serveur partagé (SV-276,
//! ADR 0017) : la relecture qu'une notification demande, et le repli.
//!
//! **La notification dit « relis », rien de plus** ([`Delivery::Changed`]).
//! Elle part d'une autre session — l'agent —, une fois son écriture faite et
//! le verrou du projet rendu : une lecture partie après qu'elle est arrivée
//! voit donc cette écriture. Chaque lecture du projet qui part, de quelque
//! appel qu'elle soit ([`Call::reads`]), éteint ce que les notifications
//! arrivées avant elle demandaient ; une notification arrivée pendant un
//! appel en vol en demande une autre, son écriture ayant pu suivre la
//! lecture.
//!
//! **La relecture ne part que quand rien ne la gêne** : aucun appel en vol,
//! aucun geste tenu — la scène relue remplacerait celle sur laquelle le
//! geste se calcule —, et pas avant [`Pace::spacing`] après la réponse du
//! dernier appel. Sous un agent qui écrit sans pause, chaque relecture
//! tient le verrou du projet que l'agent attend : relire à chaque
//! notification le ralentirait d'autant, pour des états que personne n'a
//! le temps de voir. Le délai se compte depuis la réponse, et non depuis le
//! départ : une lecture qui durerait plus que lui, sur une timeline bien
//! plus grande ou un poste chargé, serait sinon suivie sans pause d'une
//! autre, et la fenêtre tiendrait le verrou sans le rendre. Ce qu'une
//! relecture de suivi ne fait pas taire : ce qu'un geste a laissé à dire,
//! que seul l'appel suivant du propriétaire remplace (`desk.rs`).
//!
//! **Le repli n'est pas le mécanisme.** L'abonnement peut se perdre sans que
//! la fenêtre le sache : une session refaite par le client n'est abonnée à
//! rien, et le serveur retire un abonné resté sans appel au-delà de son bail
//! (ADR 0017). Au bout de [`Pace::fallback`] sans notification ni appel, la
//! fenêtre se réabonne et relit, [`Call::Fallback`], un appel à part que le
//! serveur compte à part. Il ne part jamais tant que les notifications
//! arrivent : chacune, comme chaque appel en vol, remet son délai à zéro.
//!
//! **Une fenêtre qui revient d'un long silence se réabonne avant de
//! relire.** Réduite, elle ne dessine aucune image : eframe n'appelle pas
//! son interface, et rien ne relit, ne se réabonne ni ne renouvelle le bail.
//! Son abonnement a pu tomber au bail du serveur, et sa session au délai
//! d'inactivité. Rouverte, elle trouve peut-être une notification arrivée
//! avant ; si sa dernière nouvelle date de plus que [`Pace::fallback`], ce
//! qui part est le repli, qui se réabonne, et non une relecture qui
//! laisserait la fenêtre sourde jusqu'au repli suivant.
//!
//! **Après un refus d'attache aussi**, sur le serveur partagé : l'agent qui
//! ouvre le projet après l'attache fait relire la fenêtre qui montrait
//! `no_project`. La relecture n'y ouvre jamais rien, contrairement à la
//! reprise de l'attache par « Relire » (`ask.rs`) : sur la notification de
//! la fermeture d'un projet par l'agent, elle prendrait sinon sa place
//! entre ses deux appels.
//!
//! Le modèle n'a pas d'horloge : la fenêtre lui donne l'instant de chaque
//! image, compté depuis une origine à elle. La réponse d'un appel se date à
//! la première image qui ne le voit plus en vol : celle que la réponse
//! réveille.

use std::time::Duration;

use super::desk::Flight;
use super::{Call, Op, Phase, Review};

/// Le rythme auquel la fenêtre relit le projet tant qu'un média s'y génère
/// (SV-513) : la progression ne se notifie pas, seule la fin d'une
/// génération le fait.
const GENERATING: Duration = Duration::from_secs(1);

/// Le rythme auquel la fenêtre relit d'elle-même.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Pace {
    /// Le moins de temps entre la réponse d'un appel et une relecture que
    /// des notifications font partir.
    pub spacing: Duration,
    /// Le silence au bout duquel la fenêtre se réabonne et relit : ni
    /// notification, ni appel en vol.
    pub fallback: Duration,
}

/// Ce que la fenêtre retient du serveur qu'elle suit.
#[derive(Debug)]
pub(super) struct Follow {
    /// Une notification attend sa relecture.
    changed: bool,
    /// D'où se compte le délai d'une relecture : la réponse du dernier
    /// appel vu en vol, ou le départ de la relecture de suivi qui l'est
    /// encore.
    read_at: Option<Duration>,
    /// La dernière nouvelle du serveur : une notification qui attend, un
    /// appel en vol, ou une relecture de suivi partie.
    heard_at: Option<Duration>,
    /// Un appel était en vol à la dernière image.
    flying: bool,
}

impl Follow {
    /// Rien n'a encore été notifié, ni relu.
    pub(super) const fn new() -> Self {
        Self {
            changed: false,
            read_at: None,
            heard_at: None,
            flying: false,
        }
    }

    /// Une notification est arrivée.
    pub(super) fn changed(&mut self) {
        self.changed = true;
    }

    /// `call` part : s'il lit le projet, il voit tout ce que les
    /// notifications arrivées avant lui annonçaient.
    pub(super) fn sent(&mut self, call: Option<Call>) -> Option<Call> {
        if call.as_ref().is_some_and(Call::reads) {
            self.changed = false;
        }
        call
    }

    /// Ce que l'image de l'instant `now` apprend : la réponse d'un appel
    /// qui était en vol, et la nouvelle qu'est un appel en vol ou une
    /// notification qui attend. Rend la dernière nouvelle d'avant elle.
    fn heard(&mut self, now: Duration, waiting: bool) -> Duration {
        let heard = *self.heard_at.get_or_insert(now);
        if self.flying && !waiting {
            self.read_at = Some(now);
        }
        self.flying = waiting;
        if self.changed || waiting {
            self.heard_at = Some(now);
        }
        heard
    }
}

impl Call {
    /// Vrai si l'appel lit le projet : la lecture de l'attache, une
    /// relecture, le repli, une écriture ou un import, que sa relecture
    /// suit. Pas la correction d'une réplique, que seuls ses sous-titres
    /// relus suivent (SV-354) : une notification qu'elle éteindrait ne
    /// serait jamais lue.
    #[must_use]
    pub(crate) const fn reads(&self) -> bool {
        match self {
            Self::Read | Self::Reread | Self::Fallback | Self::Import(_) => true,
            Self::Write(edit) => !matches!(edit.op, Op::Subtitles(_)),
            Self::ListTools
            | Self::Create(_)
            | Self::Describe(_)
            | Self::Hush(_)
            | Self::Caption(_)
            | Self::Frame(..)
            | Self::Glance(_)
            | Self::Still(..)
            | Self::Check(..)
            | Self::Export(_)
            | Self::Track(_)
            | Self::Halt(_)
            | Self::Play(..) => false,
        }
    }
}

impl Review {
    /// La relecture que la fenêtre fait d'elle-même à l'instant `now`, au
    /// rythme `pace`, un geste tenu si `holding` : celle qu'une notification
    /// attend, ou le repli ; rend l'appel à envoyer, que la fenêtre tient
    /// désormais pour en vol.
    ///
    /// `None` tant qu'un appel est en vol ou un geste tenu, avant que le
    /// rythme ne la permette, et dans toute phase où rien n'est à relire :
    /// avant la première réponse, après une réponse illisible, la perte du
    /// serveur ou le refus de sa porte.
    #[must_use]
    pub fn follow(&mut self, now: Duration, pace: Pace, holding: bool) -> Option<Call> {
        let waiting = self.waiting();
        let follow = &mut self.follow;
        let heard = follow.heard(now, waiting);
        // Un appel en vol, la relecture ne part pas non plus : le bureau en
        // refuse un second, et l'attache qui lit n'en admet aucun
        // (`start_following`).
        if holding {
            return None;
        }
        // Le silence se juge sur la dernière nouvelle d'avant cette image :
        // une notification qu'elle lit après un long silence ne prouve pas
        // l'abonnement d'aujourd'hui (en-tête du module).
        let spacing = self.spacing(pace);
        let follow = &mut self.follow;
        let call = if now >= heard.saturating_add(pace.fallback) {
            Call::Fallback
        } else {
            let spacing = spacing?;
            let spaced = follow.read_at.map(|at| at.saturating_add(spacing));
            (now >= spaced.unwrap_or_default()).then_some(Call::Reread)?
        };
        let call = self.start_following(call)?;
        let follow = &mut self.follow;
        (follow.read_at, follow.heard_at, follow.flying) = (Some(now), Some(now), true);
        follow.sent(Some(call))
    }

    /// L'instant où [`Review::follow`] aura peut-être un appel à rendre, si
    /// rien n'arrive d'ici là ; `None` dans toute phase où rien n'est à
    /// relire.
    #[must_use]
    pub fn due(&self, pace: Pace) -> Option<Duration> {
        if !matches!(
            self.phase,
            Phase::Attached(_) | Phase::Refused(_) | Phase::Moved
        ) {
            return None;
        }
        let follow = &self.follow;
        if let Some(spacing) = self.spacing(pace) {
            let spaced = follow.read_at.map(|at| at.saturating_add(spacing));
            return Some(spaced.unwrap_or_default());
        }
        follow.heard_at.map(|at| at.saturating_add(pace.fallback))
    }

    /// Le délai d'une relecture que rien d'autre ne retient : celui de
    /// `pace` si une notification l'attend, [`GENERATING`] au moins tant
    /// qu'un média de la scène se génère (SV-513), s'analyse (SV-522) ou
    /// se pré-rend (SV-525) ; `None` sinon.
    fn spacing(&self, pace: Pace) -> Option<Duration> {
        if self.follow.changed {
            return Some(pace.spacing);
        }
        let Phase::Attached(desk) = &self.phase else {
            return None;
        };
        let media = &desk.scene().facts().media;
        let generating = media
            .iter()
            .filter_map(|medium| medium.generated.as_ref())
            .any(super::Generation::generating);
        // Une analyse de stabilisation avance de même (SV-522).
        let analyzing = media
            .iter()
            .flat_map(|medium| &medium.steadying)
            .any(|analysis| analysis.state.pending());
        // Et le pré-rendu d'un bloc imbriqué (SV-525).
        let nesting = media.iter().any(|medium| {
            medium
                .nested
                .as_deref()
                .is_some_and(|state| matches!(state, "rendering" | "waiting"))
        });
        (generating || analyzing || nesting).then_some(GENERATING.max(pace.spacing))
    }

    /// Vrai tant qu'un appel attend sa réponse, de l'attache ou du bureau.
    fn waiting(&self) -> bool {
        match &self.phase {
            Phase::Attaching(_) => true,
            Phase::Attached(desk) => desk.flying(),
            _ => false,
        }
    }

    /// `call` part en relecture de suivi, si la phase en admet une : sur la
    /// scène montrée, sans taire ce qu'un geste a laissé à dire ; après un
    /// refus d'attache, en reprenant l'attache par une lecture qui n'ouvre
    /// rien.
    fn start_following(&mut self, call: Call) -> Option<Call> {
        match &mut self.phase {
            Phase::Attached(desk) => desk.start(Flight::Following).then_some(call),
            Phase::Refused(_) | Phase::Moved => {
                self.phase = Phase::Attaching(call.clone());
                Some(call)
            }
            // Un fichier trouvé à la place du projet neuf ne naît qu'en
            // attache enfant, que rien ne suit.
            Phase::Detached
            | Phase::Attaching(_)
            | Phase::Unexpected
            | Phase::Exists
            | Phase::Lost
            | Phase::Denied(_) => None,
        }
    }
}
