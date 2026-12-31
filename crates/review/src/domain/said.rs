//! Ce qu'un appel qui n'a pas abouti laisse à dire au-dessus de la scène
//! (SV-242, SV-240) : un refus du serveur, tel qu'il l'écrit, ou le
//! constat de ce qui ne vient pas de lui ; et, d'un dépôt de fichiers
//! (SV-350), chaque fichier qui n'est pas entré au projet, sous son nom.

use super::{Refusal, Unimported};

/// Ce qu'un appel qui n'a pas abouti laisse à dire.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Said {
    /// Le serveur a refusé : son code et son message, détails non lus.
    Refused(Refusal),
    /// Le projet a bougé sous la fenêtre : depuis la lecture, sur les clips
    /// qu'un geste nomme, et rien n'est écrit ; ou pendant une lecture, à
    /// chaque reprise, et rien n'est assemblé.
    Stale,
    /// Le fichier qu'un export écrirait est déjà là, et rien n'est lancé
    /// (SV-352) : le rendu l'écraserait, et un rendu échoué ou arrêté
    /// l'effacerait.
    Exists,
    /// Ni la réponse attendue ni un refus.
    Unexpected,
    /// Un fichier déposé dont le chemin ne part pas au serveur : le constat
    /// que la fenêtre en fait (`import.rs`).
    Unsent(&'static str),
    /// Un fichier déposé que la fenêtre n'envoie pas : un fichier d'avant
    /// lui a laissé la session douteuse (`client/import.rs`).
    Skipped,
    /// Un fichier déposé entré dans une session que la fenêtre ferme sans
    /// la sauvegarder, un fichier d'après lui l'ayant laissée douteuse :
    /// le projet ne le porte pas (`client/import.rs`).
    Unsaved,
    /// Les fichiers d'un dépôt qui ne sont pas entrés au projet, dans
    /// l'ordre du dépôt, chacun sous son nom avec ce qui l'en a empêché.
    Unimported(Vec<Unimported>),
}

impl Said {
    /// Le constat que la fenêtre affiche, ou `None` pour un refus, qui
    /// s'affiche tel que le serveur l'écrit, et pour les fichiers d'un
    /// dépôt, que leurs noms et ce qui est dit de chacun disent.
    #[must_use]
    pub const fn label(&self) -> Option<&'static str> {
        match self {
            Self::Refused(_) | Self::Unimported(_) => None,
            Self::Stale => Some("projet modifié"),
            Self::Exists => Some("fichier existant"),
            Self::Unexpected => Some("réponse inattendue"),
            Self::Unsent(constat) => Some(constat),
            Self::Skipped => Some("non envoyé"),
            Self::Unsaved => Some("non sauvegardé"),
        }
    }
}
