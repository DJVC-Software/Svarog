//! Les découpages d'une analyse (SV-436, SV-457) : tous réseaux, chaque
//! réseau, chaque niche, puis chaque réseau dans chaque niche. Les
//! derniers ne se testent qu'après leurs parents, le réseau seul et la
//! niche seule.

use std::collections::BTreeSet;

use super::sample::Sample;

/// Où un constat vaut : tous réseaux et toutes niches quand les deux sont
/// vides.
#[derive(Clone, Debug, Default, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct Scope {
    pub network: Option<String>,
    pub niche: Option<String>,
}

impl Scope {
    /// Vrai si `sample` est dans le découpage.
    pub(crate) fn holds(&self, sample: &Sample) -> bool {
        self.network
            .as_ref()
            .is_none_or(|network| *network == sample.network)
            && self
                .niche
                .as_ref()
                .is_none_or(|niche| sample.niche.as_ref() == Some(niche))
    }

    /// Les parents d'un réseau dans une niche : le réseau seul et la niche
    /// seule ; aucun pour les autres découpages.
    pub(crate) fn parents(&self) -> Vec<Self> {
        if self.network.is_none() || self.niche.is_none() {
            return Vec::new();
        }
        vec![
            Self {
                network: self.network.clone(),
                niche: None,
            },
            Self {
                network: None,
                niche: self.niche.clone(),
            },
        ]
    }
}

/// Tous réseaux, puis chaque réseau et chaque niche.
pub(crate) fn broad(samples: &[Sample]) -> Vec<Scope> {
    let networks: BTreeSet<&String> = samples.iter().map(|sample| &sample.network).collect();
    let niches: BTreeSet<&String> = samples.iter().filter_map(|s| s.niche.as_ref()).collect();
    let mut scopes = vec![Scope::default()];
    scopes.extend(networks.into_iter().map(|network| Scope {
        network: Some(network.clone()),
        niche: None,
    }));
    scopes.extend(niches.into_iter().map(|niche| Scope {
        network: None,
        niche: Some(niche.clone()),
    }));
    scopes
}

/// Chaque réseau dans chaque niche.
pub(crate) fn nested(samples: &[Sample]) -> Vec<Scope> {
    let pairs: BTreeSet<(&String, &String)> = samples
        .iter()
        .filter_map(|sample| Some((&sample.network, sample.niche.as_ref()?)))
        .collect();
    pairs
        .into_iter()
        .map(|(network, niche)| Scope {
            network: Some(network.clone()),
            niche: Some(niche.clone()),
        })
        .collect()
}
