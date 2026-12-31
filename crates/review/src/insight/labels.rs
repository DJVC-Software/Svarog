//! Les étiquettes d'un post (SV-438) : sa technique d'accroche, son
//! format, son ton, son appel à l'action, sa structure et son sujet. Trois
//! sources, dont la plus sûre l'emporte axe par axe, et dont l'origine se
//! garde : la main, puis l'agent, puis les règles d'indices (« devinée »).

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};

pub(crate) use super::axis::{Axis, Source};

/// Les étiquettes d'un post venues d'une seule source : un identifiant du
/// catalogue par axe, ou rien.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Tags {
    #[serde(skip_serializing_if = "Option::is_none")]
    pub hook: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub format: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub tone: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub cta: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub structure: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub topic: Option<String>,
}

impl Tags {
    pub(crate) const fn get(&self, axis: Axis) -> Option<&String> {
        match axis {
            Axis::Hook => self.hook.as_ref(),
            Axis::Format => self.format.as_ref(),
            Axis::Tone => self.tone.as_ref(),
            Axis::Cta => self.cta.as_ref(),
            Axis::Structure => self.structure.as_ref(),
            Axis::Topic => self.topic.as_ref(),
        }
    }

    /// Pose `id` sur `axis`, ou l'en retire.
    pub(crate) fn set(&mut self, axis: Axis, id: Option<String>) {
        *self.slot(axis) = id;
    }

    const fn slot(&mut self, axis: Axis) -> &mut Option<String> {
        match axis {
            Axis::Hook => &mut self.hook,
            Axis::Format => &mut self.format,
            Axis::Tone => &mut self.tone,
            Axis::Cta => &mut self.cta,
            Axis::Structure => &mut self.structure,
            Axis::Topic => &mut self.topic,
        }
    }
}

/// Une étiquette retenue, et sa source.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Label {
    pub id: String,
    pub source: Source,
}

/// Les étiquettes posées à la main et par l'agent, par clé de post, et la
/// niche de chaque compte ; gardées dans le cache de Diffusion.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Labels {
    pub hand: BTreeMap<String, Tags>,
    pub agent: BTreeMap<String, Tags>,
    /// La niche de chaque compte, par son identifiant Buffer.
    pub niches: BTreeMap<String, String>,
}

impl Labels {
    /// L'étiquette de `axis` pour le post `key` : la main, puis l'agent,
    /// puis `guessed`.
    pub(crate) fn resolve(&self, key: &str, axis: Axis, guessed: &Tags) -> Option<Label> {
        let from = |tags: Option<&Tags>, source| {
            let id = tags?.get(axis)?.clone();
            Some(Label { id, source })
        };
        from(self.hand.get(key), Source::Hand)
            .or_else(|| from(self.agent.get(key), Source::Agent))
            .or_else(|| from(Some(guessed), Source::Guess))
    }

    /// Pose à la main `id` sur `axis` du post `key`, ou l'en retire.
    pub(crate) fn hand_set(&mut self, key: &str, axis: Axis, id: Option<String>) {
        let tags = self.hand.entry(key.to_owned()).or_default();
        tags.set(axis, id);
        if *tags == Tags::default() {
            self.hand.remove(key);
        }
    }
}
