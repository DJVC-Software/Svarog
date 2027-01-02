//! Le moniteur (SV-357) : l'image composée de la timeline à la tête de
//! lecture, que `preview` rend (SV-149), et la file de ses demandes.
//!
//! **Une image à la fois, la dernière visée retenue.** Un rendu dure des
//! centaines de millisecondes, et la tête de lecture bouge plus vite. Tant
//! qu'une image est en vol, chaque nouvelle visée remplace la précédente
//! sans partir ; la réponse arrivée, la dernière part, et elle seule. Les
//! visées d'entre-temps ne coûtent rien au serveur.
//!
//! **Une visée, c'est un instant et une scène.** L'image se redemande quand
//! la tête de lecture bouge, mais aussi quand une lecture remplace la scène
//! au même instant : la génération de la scène, que le bureau compte
//! (`desk.rs`), en fait partie.
//!
//! **Hors du bureau.** Le bureau tient un seul appel en vol, lecture ou
//! écriture ; une image n'en est pas un : elle n'écrit rien et ne change pas
//! la scène, et un geste n'a pas à attendre qu'elle soit rendue pour être
//! proposé. Le client fait partir les appels dans l'ordre où ils viennent
//! (`client.rs`) : une écriture proposée pendant un rendu part après lui.

use svarog_timeline::Timecode;

use super::{Call, Desk, Phase, Review, Said};

/// Ce qu'une image vise : un instant de la timeline, sur une scène, ou
/// du contenu du bloc ouvert (SV-551).
#[derive(Debug, Clone, PartialEq, Eq)]
struct Aim {
    at: Timecode,
    generation: u64,
    block: Option<String>,
}

/// Une image reçue : l'instant de la trame qu'elle montre, ses dimensions,
/// et ses pixels, RVBA ligne après ligne.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Shot {
    /// L'instant de la trame, calé par le serveur sur la grille du projet.
    pub at: Timecode,
    /// Sa largeur, en pixels.
    pub width: u32,
    /// Sa hauteur, en pixels.
    pub height: u32,
    /// Quatre octets par pixel.
    pub rgba: Vec<u8>,
}

/// Le moniteur d'un bureau.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Monitor {
    flying: Option<Aim>,
    waiting: Option<Aim>,
    shown: Option<Aim>,
    shot: Option<Shot>,
    said: Option<Said>,
    /// Le nombre d'images reçues : la fenêtre ne recharge sa texture qu'à
    /// son changement.
    count: u64,
}

impl Monitor {
    /// La dernière image reçue, et son rang parmi celles du moniteur.
    #[must_use]
    pub const fn shot(&self) -> Option<(&Shot, u64)> {
        match &self.shot {
            Some(shot) => Some((shot, self.count)),
            None => None,
        }
    }

    /// Ce que la dernière demande d'image laisse à dire, `None` si elle a
    /// rendu son image.
    #[must_use]
    pub const fn said(&self) -> Option<&Said> {
        self.said.as_ref()
    }

    /// `aim` visée : l'appel à envoyer s'il faut une image et qu'aucune
    /// n'est en vol.
    fn aim(&mut self, aim: Aim) -> Option<Call> {
        if self.flying.is_some() {
            self.waiting = (self.flying.as_ref() != Some(&aim)).then_some(aim);
            return None;
        }
        if self.shown.as_ref() == Some(&aim) {
            return None;
        }
        let call = Call::Frame(aim.at, aim.block.clone());
        self.flying = Some(aim);
        Some(call)
    }

    /// La réponse de l'image en vol ; l'appel de la dernière visée retenue
    /// pendant son vol, s'il en reste une autre.
    fn land(&mut self, framed: Result<Shot, Said>) -> Option<Call> {
        self.shown = self.flying.take();
        match framed {
            Ok(shot) => {
                self.shot = Some(shot);
                self.said = None;
                self.count += 1;
            }
            Err(said) => self.said = Some(said),
        }
        let next = self.waiting.take()?;
        self.aim(next)
    }
}

impl Desk {
    /// Le moniteur de ce bureau.
    #[must_use]
    pub const fn monitor(&self) -> &Monitor {
        &self.monitor
    }
}

impl Review {
    /// Vise l'instant `at` de la scène montrée, dans le bloc ouvert s'il en
    /// est un ([`Review::look_inside`]) : rend la demande d'image à
    /// envoyer, `None` sans scène, si l'image visée est déjà montrée, ou
    /// tant qu'une autre est en vol — la visée part alors à sa réponse.
    #[must_use]
    pub fn frame(&mut self, at: Timecode) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let aim = Aim {
            at,
            generation: desk.generation,
            block: self.playback.block().map(str::to_owned),
        };
        desk.monitor.aim(aim)
    }

    /// La réponse d'une demande d'image, et la demande suivante s'il en
    /// reste une ; rien hors d'une scène montrée.
    pub(super) fn framed(&mut self, framed: Result<Shot, Said>) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        desk.monitor.land(framed)
    }
}
