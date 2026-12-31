//! Codes de sortie de `svarog`, stables : un script s'y fie
//! (le journal des tickets, SV-169).

use std::process::ExitCode;

/// Ce qu'un code de sortie de `svarog` veut dire. La table ne bouge pas :
/// un script distingue une entrée absente d'un ffmpeg qui a échoué par le
/// code seul, sans lire le message.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Exit {
    /// La commande a fait ce qu'on lui demandait.
    Success,
    /// Ligne de commande refusée : option ou sous-commande inconnue, valeur
    /// invalide, commande pas encore disponible, configuration invalide.
    Usage,
    /// Une entrée manque ou ne se lit pas : fichier, chemin, projet.
    Input,
    /// L'exécution a échoué en cours de route : ffmpeg, réseau.
    Execution,
    /// Interrompu (Ctrl-C) : `render` (SV-172) a demandé l'arrêt du rendu
    /// puis attendu que la file le consigne annulé, sa sortie partielle
    /// effacée. Un rendu qui échoue garde son code à lui.
    Interrupted,
}

impl Exit {
    /// Le code que le processus rend.
    #[must_use]
    pub const fn code(self) -> u8 {
        match self {
            Self::Success => 0,
            Self::Usage => 1,
            Self::Input => 2,
            Self::Execution => 3,
            Self::Interrupted => 4,
        }
    }
}

impl From<Exit> for ExitCode {
    fn from(exit: Exit) -> Self {
        Self::from(exit.code())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_outcome_has_its_documented_code() {
        let table = [
            (Exit::Success, 0),
            (Exit::Usage, 1),
            (Exit::Input, 2),
            (Exit::Execution, 3),
            (Exit::Interrupted, 4),
        ];
        for (exit, code) in table {
            assert_eq!(exit.code(), code, "{exit:?}");
        }
    }

    #[test]
    fn no_two_outcomes_share_a_code() {
        let all = [
            Exit::Success,
            Exit::Usage,
            Exit::Input,
            Exit::Execution,
            Exit::Interrupted,
        ];
        let mut codes: Vec<u8> = all.iter().map(|exit| exit.code()).collect();
        codes.sort_unstable();
        codes.dedup();
        assert_eq!(codes.len(), all.len());
    }
}
