//! Les clés d'API Buffer du poste (SV-370) : une par organisation Buffer,
//! collées dans Réglages. Le fichier qui les garde est lu et écrit par le
//! binaire, à la frontière, avec des droits que seul son propriétaire lit ;
//! ici, seulement le jugement de ce qu'il porte.
//!
//! **Une clé ne se montre jamais** : elle voyage en [`SecretString`], que
//! `Debug` masque, et seul l'en-tête de la requête l'expose.

use serde::{Deserialize, Serialize};
use svarog_platform::secret::SecretString;

/// Les clés, dans l'ordre où elles ont été collées.
#[derive(Clone, Debug, Default)]
pub struct BufferKeys(Vec<SecretString>);

/// Ce que le fichier porte.
#[derive(Default, Serialize, Deserialize)]
struct Written {
    #[serde(default)]
    keys: Vec<String>,
}

/// Pourquoi une clé collée n'est pas gardée.
#[derive(Clone, Copy, Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum KeyRefusal {
    #[error("aucune clé collée")]
    Empty,
    /// Un blanc ou un caractère de contrôle ne passerait pas dans l'en-tête
    /// `Authorization`, et trahit presque toujours un collage de trop.
    #[error("une clé tient sur une ligne, sans espace")]
    Malformed,
    #[error("cette clé est déjà gardée")]
    Known,
}

impl BufferKeys {
    /// Les clés que `bytes` portent ; aucune s'ils ne se lisent pas. Une
    /// clé vide, mal formée ou en double s'oublie sans faire refuser les
    /// autres.
    #[must_use]
    pub fn read(bytes: &[u8]) -> Self {
        let written: Written = serde_json::from_slice(bytes).unwrap_or_default();
        let mut keys = Self::default();
        for key in &written.keys {
            // Une clé refusée au collage l'est aussi à la relecture.
            let _refused = keys.add(key);
        }
        keys
    }

    /// Les clés telles que le fichier les garde.
    ///
    /// # Errors
    ///
    /// Celle de `serde_json`, qui n'arrive pas sur ces types.
    pub fn write(&self) -> serde_json::Result<Vec<u8>> {
        let keys = self.0.iter().map(|key| key.expose_secret().to_owned());
        serde_json::to_vec_pretty(&Written {
            keys: keys.collect(),
        })
    }

    /// Garde `pasted`, blancs d'entourage retirés.
    pub(crate) fn add(&mut self, pasted: &str) -> Result<(), KeyRefusal> {
        let key = pasted.trim();
        if key.is_empty() {
            return Err(KeyRefusal::Empty);
        }
        if !key.chars().all(|c| c.is_ascii_graphic()) {
            return Err(KeyRefusal::Malformed);
        }
        if self.0.iter().any(|known| known.expose_secret() == key) {
            return Err(KeyRefusal::Known);
        }
        self.0.push(SecretString::new(key));
        Ok(())
    }

    /// Retire la clé de rang `index` ; sans effet hors de la liste.
    pub(crate) fn remove(&mut self, index: usize) {
        if index < self.0.len() {
            self.0.remove(index);
        }
    }

    /// Les clés, dans leur ordre.
    pub(crate) fn all(&self) -> &[SecretString] {
        &self.0
    }
}
