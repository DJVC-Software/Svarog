//! Les blocs imbriqués dans l'index (SV-525, ADR 0023) : poser un
//! contenu, dire sous quelle clé il se rend, adopter le fichier rendu.
//!
//! **Au régime des médias générés** (ADR 0021, `generated_entry.rs`) : un
//! bloc prend son identifiant à la pose, avant tout fichier, et c'est lui
//! que les clips citent. Son fichier est le rendu sans perte de son
//! contenu, qui devient son entrée à l'adoption ; tant qu'il n'en a pas, la
//! timeline le lit à la forme que son contenu promet.
//!
//! **La clé dit tout ce dont le rendu dépend** : le contenu écrit, les
//! réglages de la timeline, et l'empreinte de chaque média cité — celle
//! d'un bloc cité étant celle de son propre fichier. Un média cité sans
//! entrée n'a pas d'empreinte : le bloc attend, sans clé.

use serde::{Deserialize, Serialize};
use svarog_timeline::{FrameRate, IdGen, MediaId, MediaRef, Nest, TimelineSettings};

use super::{MediaEntry, MediaIndex, unix_now};
use crate::domain::Error;
use crate::fingerprint::fingerprint;
use crate::port::Prober;

/// Ce que la clé d'un rendu garde de son empreinte : 32 caractères
/// hexadécimaux, comme celle d'une recette.
const KEY_LENGTH: usize = 32;

/// Un bloc imbriqué, tel que l'index le garde.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Nested {
    /// Le nom que la fenêtre et `media_list` montrent : « Bloc 1 ».
    pub name: String,
    /// Le contenu, gardé une fois pour tous les clips qui le citent.
    pub nest: Nest,
    /// La cadence de la timeline où il a été fait : celle de son image.
    pub frame_rate: FrameRate,
    /// La clé du fichier que l'entrée du bloc sert ; `None` tant qu'aucun
    /// rendu n'a abouti.
    pub served: Option<String>,
}

impl Nested {
    /// Le bloc tel que la timeline le lit sous `id`, sans fichier encore.
    #[must_use]
    pub(super) fn promised(&self, id: MediaId) -> MediaRef {
        self.nest.media_ref(id, self.frame_rate)
    }
}

impl MediaIndex {
    /// Pose le contenu `nest` sous un identifiant neuf de `ids`, nommé
    /// d'après le rang du bloc dans l'index, sans fichier.
    ///
    /// # Errors
    ///
    /// [`Error::IdsExhausted`] si le générateur n'a plus d'identifiant.
    pub fn pose_nest(
        &mut self,
        ids: &mut IdGen,
        nest: Nest,
        frame_rate: FrameRate,
    ) -> Result<MediaId, Error> {
        let id = ids.fresh().map_err(|source| Error::IdsExhausted {
            path: "bloc".into(),
            source,
        })?;
        let name = format!("Bloc {}", self.nested.len() + 1);
        let served = None;
        let nested = Nested {
            name,
            nest,
            frame_rate,
            served,
        };
        self.nested.insert(id, nested);
        Ok(id)
    }

    /// Le bloc `id` ; `None` pour un média qui n'en est pas un.
    #[must_use]
    pub fn nested(&self, id: MediaId) -> Option<&Nested> {
        self.nested.get(&id)
    }

    /// Les blocs, par identifiant croissant.
    pub fn nested_media(&self) -> impl Iterator<Item = (MediaId, &Nested)> {
        self.nested.iter().map(|(id, nested)| (*id, nested))
    }

    /// La clé du rendu du bloc `id` aux réglages `settings` ; `None` s'il
    /// n'est pas un bloc, ou si un média qu'il cite n'a pas encore de
    /// fichier.
    #[must_use]
    pub fn nest_key(&self, id: MediaId, settings: TimelineSettings) -> Option<String> {
        let nested = self.nested.get(&id)?;
        let mut hasher = blake3::Hasher::new();
        let written = serde_json::json!({ "nest": nested.nest, "settings": settings });
        hasher.update(written.to_string().as_bytes());
        for cited in nested.nest.cited() {
            let entry = self.entries.get(&cited)?;
            hasher.update(entry.fingerprint.to_string().as_bytes());
        }
        let mut key = hasher.finalize().to_hex().to_string();
        key.truncate(KEY_LENGTH);
        Some(key)
    }

    /// Fait du fichier rendu en `path`, sous la clé `key`, l'entrée du
    /// bloc `id`, à la place de celui d'avant.
    ///
    /// # Errors
    ///
    /// [`Error::UnknownMedia`] si `id` n'est pas un bloc ; celles de la
    /// sonde et de l'empreinte. L'entrée d'avant reste alors.
    pub fn adopt_nest(
        &mut self,
        prober: &(impl Prober + ?Sized),
        id: MediaId,
        rendered: super::Produced<'_>,
    ) -> Result<(), Error> {
        if !self.nested.contains_key(&id) {
            return Err(Error::UnknownMedia { id });
        }
        let info = prober.probe(rendered.path)?;
        let print = fingerprint(rendered.path, info.duration)?;
        let entry = MediaEntry {
            path: rendered.path.to_path_buf(),
            fingerprint: print,
            info,
            proxy: None,
            imported_at: unix_now(),
        };
        self.entries.insert(id, entry);
        if let Some(nested) = self.nested.get_mut(&id) {
            nested.served = Some(rendered.key.to_owned());
        }
        Ok(())
    }
}

#[cfg(test)]
pub(super) mod tests;
