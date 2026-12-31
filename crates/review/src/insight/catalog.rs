//! Le catalogue des techniques d'accroche, des formats, des tons, des
//! appels à l'action et des structures, et les profils de niche
//! (SV-438) : le vocabulaire commun qui nomme ce que fait un post, pour
//! toute niche. Livré avec Svarog dans `catalog/*.toml`, embarqué à la
//! compilation et validé par les épreuves ; l'utilisateur ajoute ou
//! complète des niches dans `niches.toml` du dossier de données
//! (`docs/analyse/catalogue.md`).

use std::collections::HashSet;

use serde::Deserialize;
use svarog_timeline::Cues;

const HOOKS: &str = include_str!("catalog/hooks.toml");
const FORMATS: &str = include_str!("catalog/formats.toml");
const STYLES: &str = include_str!("catalog/styles.toml");
const NICHES: &str = include_str!("catalog/niches.toml");

/// Ce qu'une entrée dit dans une langue.
#[derive(Clone, Debug, Default, PartialEq, Eq, Deserialize)]
pub(crate) struct Words {
    pub name: String,
    pub definition: String,
    pub example: String,
}

/// Une technique, un format, un ton, un appel ou une structure.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Entry {
    /// Stable : les étiquettes le gardent.
    pub id: String,
    pub fr: Words,
    pub en: Words,
    /// Ses indices de repérage (`svarog_timeline::Cues`).
    #[serde(default)]
    pub cues: Cues,
}

/// Un sujet propre à une niche.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Topic {
    pub id: String,
    pub fr: String,
    pub en: String,
    #[serde(default)]
    pub words: Vec<String>,
}

/// Un profil de niche : ses sujets et ses accroches propres.
#[derive(Clone, Debug, PartialEq, Eq, Deserialize)]
pub(crate) struct Niche {
    pub id: String,
    pub fr: String,
    pub en: String,
    #[serde(default)]
    pub topics: Vec<Topic>,
    #[serde(default)]
    pub hooks: Vec<Entry>,
}

/// Ce que porte un fichier du catalogue ; chaque liste peut manquer.
#[derive(Default, Deserialize)]
#[serde(default)]
struct Sheet {
    hooks: Vec<Entry>,
    formats: Vec<Entry>,
    tones: Vec<Entry>,
    ctas: Vec<Entry>,
    structures: Vec<Entry>,
    niches: Vec<Niche>,
}

/// Ce qui refuse un fichier du catalogue.
#[derive(Debug, PartialEq, Eq, thiserror::Error)]
pub(crate) enum CatalogError {
    #[error("catalogue illisible : {0}")]
    Unreadable(String),
    #[error("identifiant en double : {0}")]
    Duplicate(String),
    #[error("{0} : définition ou exemple manquant en français ou en anglais")]
    Incomplete(String),
}

/// Le catalogue : le commun, et les niches.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Catalog {
    pub hooks: Vec<Entry>,
    pub formats: Vec<Entry>,
    pub tones: Vec<Entry>,
    pub ctas: Vec<Entry>,
    pub structures: Vec<Entry>,
    pub niches: Vec<Niche>,
}

impl Catalog {
    /// Le catalogue livré avec Svarog.
    ///
    /// # Errors
    ///
    /// Une [`CatalogError`] si un fichier livré est faux ; les épreuves
    /// le gardent.
    pub(crate) fn shipped() -> Result<Self, CatalogError> {
        let mut catalog = Self::default();
        for text in [HOOKS, FORMATS, STYLES, NICHES] {
            catalog.absorb(read(text)?);
        }
        catalog.validate()?;
        Ok(catalog)
    }

    /// Ajoute les niches du fichier de l'utilisateur `text` : une niche
    /// connue gagne ses sujets et ses accroches, une autre s'ajoute.
    ///
    /// # Errors
    ///
    /// Une [`CatalogError`] si le fichier ne se lit pas ou ferait un
    /// catalogue faux ; le catalogue reste alors tel qu'il était.
    pub(crate) fn with_user(&self, text: &str) -> Result<Self, CatalogError> {
        let mut merged = self.clone();
        merged.absorb(read(text)?);
        merged.validate()?;
        Ok(merged)
    }

    /// Les accroches du commun, puis celles de la niche `niche`.
    pub(crate) fn hooks_of(&self, niche: Option<&str>) -> Vec<&Entry> {
        let own = self.niche(niche).into_iter().flat_map(|niche| &niche.hooks);
        self.hooks.iter().chain(own).collect()
    }

    /// La niche `id`.
    pub(crate) fn niche(&self, id: Option<&str>) -> Option<&Niche> {
        let id = id?;
        self.niches.iter().find(|niche| niche.id == id)
    }

    fn absorb(&mut self, sheet: Sheet) {
        self.hooks.extend(sheet.hooks);
        self.formats.extend(sheet.formats);
        self.tones.extend(sheet.tones);
        self.ctas.extend(sheet.ctas);
        self.structures.extend(sheet.structures);
        for niche in sheet.niches {
            match self.niches.iter_mut().find(|kept| kept.id == niche.id) {
                Some(kept) => {
                    kept.topics.extend(niche.topics);
                    kept.hooks.extend(niche.hooks);
                }
                None => self.niches.push(niche),
            }
        }
    }

    /// Identifiants uniques par liste (les accroches des niches avec
    /// celles du commun), et chaque entrée définie et illustrée dans les
    /// deux langues.
    fn validate(&self) -> Result<(), CatalogError> {
        let niche_hooks = self.niches.iter().flat_map(|niche| &niche.hooks);
        let hooks: Vec<&Entry> = self.hooks.iter().chain(niche_hooks).collect();
        let lists = [
            hooks,
            self.formats.iter().collect(),
            self.tones.iter().collect(),
            self.ctas.iter().collect(),
            self.structures.iter().collect(),
        ];
        for list in &lists {
            unique(list.iter().map(|entry| entry.id.as_str()))?;
            if let Some(entry) = list.iter().find(|entry| !complete(entry)) {
                return Err(CatalogError::Incomplete(entry.id.clone()));
            }
        }
        unique(self.niches.iter().map(|niche| niche.id.as_str()))?;
        let topics = self.niches.iter().flat_map(|niche| &niche.topics);
        unique(topics.map(|topic| topic.id.as_str()))
    }
}

fn read(text: &str) -> Result<Sheet, CatalogError> {
    toml::from_str(text).map_err(|error| CatalogError::Unreadable(error.to_string()))
}

fn unique<'a>(ids: impl Iterator<Item = &'a str>) -> Result<(), CatalogError> {
    let mut seen = HashSet::new();
    for id in ids {
        if id.trim().is_empty() || !seen.insert(id) {
            return Err(CatalogError::Duplicate(id.to_owned()));
        }
    }
    Ok(())
}

fn complete(entry: &Entry) -> bool {
    [&entry.fr, &entry.en].iter().all(|words| {
        [&words.name, &words.definition, &words.example]
            .iter()
            .all(|text| !text.trim().is_empty())
    })
}
