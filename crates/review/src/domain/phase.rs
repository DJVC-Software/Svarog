//! Les phases de la fenêtre, et le constat que chacune affiche.
//!
//! Un constat est un libellé court, jamais une phrase ni un conseil : la
//! fenêtre ne porte que des libellés et des données. Un refus n'en a pas :
//! il s'affiche tel que le serveur l'écrit, son code et son message, sans
//! un mot ajouté.

use serde::Deserialize;

use super::{Call, Desk, Said};

/// Où en est la fenêtre avec son serveur.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Phase {
    /// Aucun serveur n'a encore répondu.
    Detached,
    /// Le serveur est là ; l'attache attend la réponse à cet appel.
    Attaching(Call),
    /// Le serveur a lu le projet : voici ce que la dernière lecture donne
    /// à dessiner, et l'appel en vol qui la concerne.
    Attached(Desk),
    /// Le serveur a refusé un appel de l'attache.
    Refused(Refusal),
    /// Le serveur a répondu autre chose que la réponse ou un refus.
    Unexpected,
    /// La lecture de l'attache a vu la timeline bouger à chaque reprise :
    /// la relecture la reprend.
    Moved,
    /// La création a trouvé le fichier du projet neuf déjà écrit (SV-355) :
    /// rien n'est créé, et la relecture lit ce fichier.
    Exists,
    /// Le serveur n'est plus là.
    Lost,
    /// La porte du serveur partagé a refusé l'attache : rien ne la
    /// reprend.
    Denied(Refusal),
}

/// Un refus d'outil, tel que le serveur l'écrit (ADR 0007) ; ou celui de la
/// porte du serveur partagé, son statut HTTP en code et son corps en
/// message (ADR 0016).
///
/// `details` n'est pas lu : il nomme des identifiants pour l'agent, et la
/// fenêtre ne montre que ce que le domaine dit.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
pub struct Refusal {
    /// Le code stable du refus.
    pub code: String,
    /// Le message du domaine.
    pub message: String,
}

impl Phase {
    /// Le constat que la fenêtre affiche, ou `None` quand ce sont les
    /// données qui parlent : la scène lue, ou le refus tel qu'il est
    /// écrit. Ce qu'un appel du bureau laisse à dire est au
    /// [`Desk`](super::Desk).
    #[must_use]
    pub const fn label(&self) -> Option<&'static str> {
        match self {
            Self::Detached => Some("non attaché"),
            Self::Attaching(Call::Create(_)) => Some("création"),
            Self::Attaching(_) => Some("ouverture"),
            Self::Attached(_) | Self::Refused(_) | Self::Denied(_) => None,
            Self::Unexpected => Some("réponse inattendue"),
            // Le constat même d'une relecture qui a vu bouger la timeline.
            Self::Moved => Said::Stale.label(),
            Self::Exists => Some("fichier existant"),
            Self::Lost => Some("serveur perdu"),
        }
    }

    /// L'appel que la phase attend, s'il y en a un. Une écriture n'en est
    /// pas, ni la relecture d'une scène montrée :
    /// [`Review::propose`](super::Review::propose) et
    /// [`Review::reread`](super::Review::reread) les rendent en partant, et
    /// leur réponse n'appelle rien.
    pub(super) fn in_flight(&self) -> Option<Call> {
        match self {
            Self::Attaching(call) => Some(call.clone()),
            Self::Detached
            | Self::Attached(_)
            | Self::Refused(_)
            | Self::Unexpected
            | Self::Moved
            | Self::Exists
            | Self::Lost
            | Self::Denied(_) => None,
        }
    }
}
