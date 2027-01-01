//! Ce que la carte « Généré par … » et « Nouveau média généré… » demandent
//! d'un média généré (SV-513) : une recette posée à ses valeurs par
//! défaut, une valeur ou une durée réglée, une génération arrêtée, chacun
//! un seul `media_import {recipe}`.
//!
//! **Une valeur qui ne change rien ne part pas**, comme un réglage de
//! clip : la recette inchangée ne régénérerait rien, mais l'appel
//! tiendrait le verrou du projet pour rien. Le reste part tel que le geste
//! le demande : le serveur juge la valeur contre le manifeste, et la
//! fenêtre ne recopie pas ses règles.
//!
//! **Sa garde est vide** : une recette ne se place pas sur la timeline, et
//! le clip qui cite le média n'a pas à rester où il est pour qu'elle
//! change. Une piste verrouillée ne l'arrête pas non plus : le média n'y
//! appartient pas.

use std::collections::BTreeMap;

use serde_json::Value;
use svarog_timeline::Timecode;

use super::{Edit, Op};
use crate::domain::scene::{Generation, Scene};

/// Ce qu'on demande d'une recette.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Tune {
    /// Une recette neuve de ce générateur, à ses valeurs par défaut.
    Pose {
        /// L'extension, par son nom.
        extension: String,
        /// Le générateur, par son identifiant.
        generator: String,
    },
    /// La recette du média réglée : ces valeurs, cette durée.
    Retune {
        /// Le média généré, tel que le catalogue l'écrit.
        media: String,
        /// Les valeurs changées, sous le nom de leur paramètre.
        values: BTreeMap<String, Value>,
        /// La durée, en secondes décimales (`"6.5"`) ; inchangée sans elle.
        duration: Option<String>,
    },
    /// La génération en cours du média arrêtée, sa recette gardée.
    Cancel {
        /// Le média généré.
        media: String,
    },
}

impl Edit {
    /// Une recette neuve du générateur `generator` de l'extension
    /// `extension`, à ses valeurs par défaut.
    #[must_use]
    pub fn pose_recipe(extension: &str, generator: &str) -> Self {
        recipe(Tune::Pose {
            extension: extension.to_owned(),
            generator: generator.to_owned(),
        })
    }

    /// La valeur `value` du paramètre `name` du média généré `media` ;
    /// `None` si la scène ne le dit pas généré, ou s'il l'a déjà.
    #[must_use]
    pub fn retune(scene: &Scene, media: &str, (name, value): (String, Value)) -> Option<Self> {
        let made = generated(scene, media)?;
        (made.values.get(&name) != Some(&value)).then(|| {
            recipe(Tune::Retune {
                media: media.to_owned(),
                values: BTreeMap::from([(name, value)]),
                duration: None,
            })
        })
    }

    /// La durée du média généré `media` à `tenths` dixièmes de seconde ;
    /// `None` s'il n'est pas généré, ou s'il dure déjà autant.
    #[must_use]
    pub fn lengthen_recipe(scene: &Scene, media: &str, tenths: u32) -> Option<Self> {
        let made = generated(scene, media)?;
        let asked = Timecode::new(i64::from(tenths), 10).ok()?;
        (made.duration != asked).then(|| {
            recipe(Tune::Retune {
                media: media.to_owned(),
                values: BTreeMap::new(),
                duration: Some(format!("{}.{}", tenths / 10, tenths % 10)),
            })
        })
    }

    /// L'arrêt de la génération en cours du média `media` ; `None` si
    /// rien ne s'y génère.
    #[must_use]
    pub fn cancel_generation(scene: &Scene, media: &str) -> Option<Self> {
        generated(scene, media)?.generating().then(|| {
            recipe(Tune::Cancel {
                media: media.to_owned(),
            })
        })
    }
}

/// L'écriture de `tune`, sans garde (en-tête du module).
fn recipe(tune: Tune) -> Edit {
    Edit {
        op: Op::Recipe(tune),
        guard: Vec::new(),
    }
}

/// Ce que la scène dit du média généré `media`.
fn generated<'s>(scene: &'s Scene, media: &str) -> Option<&'s Generation> {
    let medium = scene
        .facts()
        .media
        .iter()
        .find(|medium| medium.id == media)?;
    medium.generated.as_ref()
}
