//! Règles de la forme écrite et leur violation : ce qu'un texte doit être
//! pour se relire en une valeur du domaine.
//!
//! Un sous-enum de [`Error`](crate::Error), qui l'enveloppe par
//! [`Error::Parse`](crate::Error::Parse), comme les règles des liens : les
//! formes écrites se lisent ensemble, et `error.rs` reste à sa taille.

/// Forme écrite refusée à la relecture.
#[derive(Debug, Clone, PartialEq, Eq, thiserror::Error)]
pub enum ParseError {
    /// Une couleur s'écrit `#rrggbbaa` : huit chiffres hexadécimaux derrière
    /// `#`, rien de moins, rien de plus.
    #[error("« {text} » n'est pas une couleur #rrggbbaa")]
    InvalidColor {
        /// Texte refusé.
        text: String,
    },
    /// Le temps et les proportions s'écrivent `num/den` : deux entiers
    /// décimaux séparés par `/`, chacun en écriture canonique (`serialize.rs`).
    #[error("« {text} » n'est pas une fraction num/den")]
    InvalidRatio {
        /// Texte refusé.
        text: String,
    },
    /// Ce que ffmpeg mesure s'écrit `chiffres[.chiffres]` : ni signe, ni
    /// exposant, au plus neuf décimales, et le tout tient dans `i64`
    /// (`decimal.rs`).
    #[error("« {text} » n'est pas un décimal chiffres[.chiffres]")]
    InvalidDecimal {
        /// Texte refusé.
        text: String,
    },
}
