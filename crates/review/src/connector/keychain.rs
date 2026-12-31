//! Les clés de tous les connecteurs (SV-495) : pour chacun, ses clés dans
//! l'ordre où elles ont été collées, jugées comme celles de Buffer
//! ([`BufferKeys`], une clé par ligne, sans doublon). Le rang d'une clé
//! range ses comptes : il est celui de sa liste.
//!
//! **Une clé ne se montre jamais** : elle reste en `SecretString`, et ne
//! sort d'ici que vers le trousseau (`vault.rs`) ou l'en-tête d'une
//! requête.

use std::collections::BTreeMap;

use svarog_platform::secret::SecretString;

use crate::buffer::BufferKeys;

/// L'identifiant de Buffer, le premier connecteur.
pub(crate) const BUFFER: &str = "buffer";

/// Les clés, connecteur par connecteur.
#[derive(Clone, Debug, Default)]
pub(crate) struct Keychain(BTreeMap<String, BufferKeys>);

impl Keychain {
    /// Les clés `keys` de Buffer, et aucune autre.
    pub(crate) fn buffer(keys: BufferKeys) -> Self {
        let mut chain = Self::default();
        chain.0.insert(BUFFER.to_owned(), keys);
        chain
    }

    /// Les clés du connecteur `id` ; aucune s'il n'en a pas.
    pub(crate) fn of(&self, id: &str) -> &[SecretString] {
        self.0.get(id).map_or(&[], BufferKeys::all)
    }

    /// Les clés du connecteur `id`, à changer.
    pub(crate) fn of_mut(&mut self, id: &str) -> &mut BufferKeys {
        self.0.entry(id.to_owned()).or_default()
    }

    /// Prend les clés de `other`, qui remplacent celles des mêmes
    /// connecteurs.
    pub(crate) fn adopt(&mut self, other: Self) {
        self.0.extend(other.0);
    }

    /// Les connecteurs qui ont des clés, et les leurs : Buffer d'abord,
    /// les autres dans l'ordre de leur identifiant.
    pub(crate) fn sets(&self) -> impl Iterator<Item = (&str, &[SecretString])> {
        let buffer = self.0.get_key_value(BUFFER);
        let others = self.0.iter().filter(|(id, _)| id.as_str() != BUFFER);
        buffer
            .into_iter()
            .chain(others)
            .map(|(id, keys)| (id.as_str(), keys.all()))
            .filter(|(_, keys)| !keys.is_empty())
    }

    /// Vrai si aucun connecteur n'a de clé.
    pub(crate) fn is_empty(&self) -> bool {
        self.sets().next().is_none()
    }
}
