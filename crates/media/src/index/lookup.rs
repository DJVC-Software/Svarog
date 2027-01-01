//! Ce qui se lit dans l'index sans le changer : une entrée, toutes les
//! entrées, et le média tel que la timeline le voit.

use svarog_timeline::{MediaCatalog, MediaId, MediaRef};

use super::{MediaEntry, MediaIndex, generated_entry, reference};

impl MediaIndex {
    /// Ce que l'index sait du média `id` ; `None` s'il ne le connaît pas.
    #[must_use]
    pub fn entry(&self, id: MediaId) -> Option<&MediaEntry> {
        self.entries.get(&id)
    }

    /// Toutes les entrées, par identifiant croissant — l'ordre d'import,
    /// puisqu'un identifiant ne ressert jamais.
    #[must_use]
    pub fn iter(&self) -> impl ExactSizeIterator<Item = (MediaId, &MediaEntry)> {
        self.entries.iter().map(|(id, entry)| (*id, entry))
    }

    /// Le média `id` tel que la timeline le lit ; `None` si l'index ne le
    /// connaît pas. Un média généré sans fichier encore a la forme de sa
    /// recette. Le choix des flux, quand il y en a plusieurs, est celui
    /// de `reference.rs` : le premier de chaque sorte.
    #[must_use]
    pub fn media_ref(&self, id: MediaId) -> Option<MediaRef> {
        match self.entries.get(&id) {
            Some(entry) => Some(reference::media_ref(id, &entry.info)),
            None => match self.generated.get(&id) {
                Some(generated) => Some(generated_entry::promised(id, generated)),
                None => self.nested.get(&id).map(|nested| nested.promised(id)),
            },
        }
    }

    /// Tous les médias tels que la timeline les lit.
    ///
    /// C'est ce que réclament les opérations de montage qui bornent la
    /// source d'un clip — rogner, déplacer, glisser : elles ont besoin de
    /// la durée du média de chaque clip touché, et la timeline ne la garde
    /// pas. Un catalogue plutôt qu'un média seul, parce qu'une opération
    /// peut toucher des clips liés jouant des médias différents.
    #[must_use]
    pub fn catalog(&self) -> MediaCatalog {
        let mut catalog = MediaCatalog::new();
        for (id, entry) in self.iter() {
            catalog.insert(reference::media_ref(id, &entry.info));
        }
        // Un média généré qui n'a pas encore de fichier se monte déjà, à
        // la forme que sa recette promet (SV-512).
        for (id, generated) in &self.generated {
            if !self.entries.contains_key(id) {
                catalog.insert(generated_entry::promised(*id, generated));
            }
        }
        // Un bloc pas encore rendu se monte de même, à la forme de son
        // contenu (SV-525).
        for (id, nested) in &self.nested {
            if !self.entries.contains_key(id) {
                catalog.insert(nested.promised(*id));
            }
        }
        catalog
    }
}
