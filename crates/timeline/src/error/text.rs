//! Les règles du contenu d'un calque texte : sa longueur, et ce qu'un
//! caractère peut être.
//!
//! Découpé d'`error.rs`, qui touchait ses trois cents lignes, par la
//! responsabilité que les deux règles partagent : ce qu'un titre porte.
//! La table des codes du serveur MCP en fait un bras unique, comme pour
//! [`LinkError`](super::LinkError).

use crate::text_layer::TextLayer;

/// Règle du contenu d'un calque texte violée.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum TextError {
    /// Un calque texte est un titre ou un carton, pas un document : son
    /// contenu est borné.
    #[error("texte de {len} caractères, au plus {}", TextLayer::MAX_CONTENT_CHARS)]
    TooLong {
        /// Nombre de caractères du texte refusé.
        len: usize,
    },
    /// Un caractère de commande ne se dessine pas, et le NUL ampute ce
    /// qui le porte.
    ///
    /// Mesuré sur ffmpeg 9.0.1 (SV-212) : un NUL dans le contenu termine
    /// le script de filtres à l'octet où il tombe, avant que l'analyseur
    /// de ffmpeg ne le lise. Le nœud perd `fontfile`, ses coordonnées et
    /// son étiquette de sortie, et le rendu s'arrête sur un message
    /// étranger au texte de l'auteur. Aucun échappement n'atteint ce
    /// caractère : il ne traverse pas l'analyseur, il le prive de la
    /// suite. La règle vit donc ici, à la frontière du domaine.
    ///
    /// Le saut de ligne et la tabulation restent du texte : le premier
    /// est mesuré sans danger dans un `drawtext`, le second est un blanc
    /// que l'échappement protège aux deux niveaux.
    #[error("texte : caractère de commande U+{code:04X} au caractère {index}")]
    ControlChar {
        /// Point de code refusé. Le contenu, lui, ne se journalise pas.
        code: u32,
        /// Rang du caractère dans le texte, à partir de 1.
        index: usize,
    },
    /// L'entrée ou la sortie animée d'un calque dure de 1/10 à 2 s
    /// (SV-427) : plus courte, elle ne se voit pas ; plus longue, elle
    /// mange le titre.
    #[error("animation de {num}/{den} s, entre 1/10 et 2 s")]
    MotionDuration {
        /// Numérateur de la durée refusée, en secondes.
        num: i64,
        /// Dénominateur de la durée refusée.
        den: u32,
    },
}
