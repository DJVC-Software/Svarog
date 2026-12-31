//! Les essais déclarés (SV-462), gardés dans le dossier de l'analyse du
//! cache, à côté du rapport et des étiquettes de l'agent : ni clé Buffer
//! ni texte de post n'y sont, seulement le plan de chaque essai et les
//! clés des posts qu'il a marqués.

use serde::{Deserialize, Serialize};

use super::engine::trial::{Kind, Plan, plan, power};
use super::engine::{Factor, Sample, seed};
use super::places::Places;

/// Le nom du fichier, dans le dossier de l'analyse du cache.
pub(crate) const FILE: &str = "essais.json";

/// Les essais, du plus ancien au plus récent.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub(crate) struct Trials {
    pub plans: Vec<Plan>,
}

/// Ce qu'il faut pour déclarer un essai.
pub(crate) struct Declared<'a> {
    pub account: &'a str,
    pub factor: Factor,
    pub levels: [String; 2],
    pub target: f64,
    pub noise: f64,
    pub kind: Kind,
}

impl Trials {
    /// Les essais gardés sous `places` ; aucun si le fichier manque ou ne
    /// se lit pas : un fichier abîmé ne bloque pas l'analyse.
    pub(crate) fn read(places: &Places) -> Self {
        places
            .read(FILE)
            .ok()
            .and_then(|bytes| serde_json::from_slice(&bytes).ok())
            .unwrap_or_default()
    }

    /// Écrit les essais sous `places`.
    ///
    /// # Errors
    ///
    /// Celle du disque.
    pub(crate) fn write(&self, places: &Places) -> std::io::Result<()> {
        let text = serde_json::to_string_pretty(self).map_err(std::io::Error::other)?;
        places.write(FILE, &text).map(drop)
    }

    /// Déclare l'essai `declared` à l'instant `at` ; rien sans bruit
    /// mesuré. Le générateur de son ordre est semé par l'essai lui-même.
    pub(crate) fn declare(&mut self, declared: &Declared<'_>, at: i64) -> bool {
        let Some(per_arm) = power::per_arm(declared.noise, declared.target, declared.kind) else {
            return false;
        };
        let [a, b] = &declared.levels;
        let name = format!("{}|{:?}|{a}|{b}|{at}", declared.account, declared.factor);
        self.plans.push(Plan {
            account: declared.account.to_owned(),
            factor: declared.factor,
            levels: declared.levels.clone(),
            target: declared.target,
            per_arm,
            noise: declared.noise,
            declared: at,
            seed: seed(&name),
            kind: declared.kind,
            posts: Vec::new(),
            known: std::collections::BTreeMap::new(),
        });
        true
    }

    /// Marque les posts publiés depuis la déclaration de chaque essai.
    pub(crate) fn follow(&mut self, samples: &[Sample]) -> bool {
        plan::follow(&mut self.plans, samples)
    }
}
