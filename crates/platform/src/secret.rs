//! Chaîne secrète : clé d'API, jeton. Elle ne s'écrit nulle part
//! (docs/INGENIERIE.md § 7).
//!
//! Une clé lue dans l'environnement traverse le câblage, l'adaptateur et ses
//! journaux dans ce type : `Debug` la masque, `Display` n'existe pas, et
//! seule [`SecretString::expose_secret`] la rend, là où elle part dans un
//! en-tête. Ici plutôt que dans chaque adaptateur : `ElevenLabs` (SV-100) et
//! Google TTS (SV-101) la reçoivent, le câblage (SV-102) la construit.
//!
//! La mémoire n'est pas effacée à la destruction : cela demanderait
//! `zeroize`, et rien ici ne s'en sert encore.

use std::fmt;

/// Chaîne qui ne se montre pas.
#[derive(Clone)]
pub struct SecretString(String);

impl SecretString {
    /// Enveloppe `secret` tel quel.
    #[must_use]
    pub fn new(secret: impl Into<String>) -> Self {
        Self(secret.into())
    }

    /// Le secret, pour le seul endroit qui l'envoie. Nommé pour se voir en
    /// revue.
    #[must_use]
    pub fn expose_secret(&self) -> &str {
        &self.0
    }
}

impl fmt::Debug for SecretString {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SecretString([masqué])")
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn debug_masks_the_secret_and_names_the_type() {
        let secret = SecretString::new("sk-very-secret-42");
        let shown = format!("{secret:?}");
        assert!(!shown.contains("very-secret"), "{shown}");
        assert_eq!(shown, "SecretString([masqué])");
    }

    #[test]
    fn debug_of_a_struct_holding_a_secret_masks_it_too() {
        #[derive(Debug)]
        #[allow(dead_code)]
        struct Holder {
            api_key: SecretString,
        }
        let holder = Holder {
            api_key: SecretString::new("sk-very-secret-42"),
        };
        let shown = format!("{holder:?}");
        assert!(shown.contains("api_key"), "{shown}");
        assert!(!shown.contains("very-secret"), "{shown}");
    }

    #[test]
    fn expose_secret_gives_the_secret_back_verbatim() {
        let secret = SecretString::new(String::from("sk-very-secret-42"));
        assert_eq!(secret.expose_secret(), "sk-very-secret-42");
        assert_eq!(secret.clone().expose_secret(), "sk-very-secret-42");
    }
}
