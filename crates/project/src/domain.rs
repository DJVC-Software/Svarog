//! Le projet : ce que le fichier `.svarog` porte (ADR 0005).
//!
//! Un projet assemble ce que les domaines savent déjà écrire — la
//! [`Timeline`], l'index des médias, le glossaire — sous une version de
//! schéma à lui, [`CURRENT_SCHEMA`], indépendante de la version du logiciel
//! (docs/INGENIERIE.md § 5.4) : le logiciel change à chaque release, le
//! schéma quand la forme écrite change, et c'est lui que le lecteur juge
//! avant tout (`format.rs`). Chaque structure refuse un champ inconnu : un
//! fichier est une entrée externe, validée à la frontière (§ 7), et une
//! clé que ce schéma ne connaît pas est d'un autre schéma ou d'une faute,
//! jamais d'un détail à ignorer.
//!
//! Les instants sont des secondes Unix en entier, comme
//! [`MediaEntry::imported_at`](svarog_media::MediaEntry::imported_at) : le
//! fichier n'a pas de fuseau, le crate n'a pas de dépendance calendaire, et
//! l'horloge est à l'appelant, qui remplit [`ProjectMeta`] — un test la
//! fixe, le service de projet (SV-119) la lit sur le système avant chaque
//! écriture ; [`save`](crate::save) écrit le projet tel qu'il le reçoit.

use std::collections::BTreeMap;

use serde::{Deserialize, Serialize};
use svarog_media::MediaIndex;
use svarog_speech::{Glossary, LanguageTag};
use svarog_timeline::Timeline;

use crate::subtitles::SubtitleTrack;

/// Version du schéma qu'écrit ce logiciel : `schema_version` d'un fichier
/// qu'il vient d'écrire. Monte quand la forme écrite change, avec la
/// migration qui lit la précédente (`migrations.rs`) et la fixture de la
/// nouvelle (`tests/fixtures/`).
pub const CURRENT_SCHEMA: u32 = 3;

/// Le premier schéma : la version compte à partir de 1 (ADR 0005). En
/// dessous, ce n'est pas un fichier ancien à migrer, c'est un fichier qui
/// n'a jamais été écrit par ce logiciel.
pub(crate) const FIRST_SCHEMA: u32 = 1;

/// Un projet : sa timeline, ses médias, son glossaire, ses pistes de
/// sous-titres, ses réglages, sous une version de schéma.
///
/// Se construit par [`Project::new`], à la version courante, et s'écrit et
/// se relit par [`Project::to_json`] et [`Project::from_json`].
#[derive(Debug, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct Project {
    #[cfg_attr(feature = "schema", schemars(with = "crate::schema::SchemaVersion"))]
    schema_version: u32,
    /// Nom, dates, logiciel qui l'a écrit.
    pub metadata: ProjectMeta,
    /// Le montage.
    pub timeline: Timeline,
    /// Ce que les clips désignent par identifiant.
    pub media: MediaIndex,
    /// Les termes que la traduction ne touche pas ; `None` : aucun.
    pub glossary: Option<Glossary>,
    /// Les pistes de sous-titres attachées, une par langue ; vide quand
    /// aucune ne l'est. Le texte de chacune vit dans le répertoire frère
    /// (`subtitles.rs`), à un chemin dérivé de la langue : le fichier ne
    /// porte que cet index.
    ///
    /// Relu par le visiteur de `subtitles.rs`, qui refuse deux graphies
    /// d'une même étiquette : `{"fr": …, "FR": …}` sont deux clés JSON
    /// distinctes que la remise en forme de [`LanguageTag`] confondrait,
    /// la dernière gagnant en silence.
    #[serde(deserialize_with = "crate::subtitles::index")]
    pub subtitles: BTreeMap<LanguageTag, SubtitleTrack>,
    /// Réglages du projet.
    pub settings: ProjectSettings,
}

impl Project {
    /// Projet à la version de schéma courante, sans média, sans glossaire,
    /// sans sous-titres, aux réglages par défaut.
    #[must_use]
    pub fn new(metadata: ProjectMeta, timeline: Timeline) -> Self {
        Self {
            schema_version: CURRENT_SCHEMA,
            metadata,
            timeline,
            media: MediaIndex::default(),
            glossary: None,
            subtitles: BTreeMap::new(),
            settings: ProjectSettings::default(),
        }
    }

    /// Version du schéma du projet : la courante, qu'il ait été construit
    /// ici ou lu d'un fichier — un fichier d'un schéma passé est migré à
    /// la lecture.
    #[must_use]
    pub const fn schema_version(&self) -> u32 {
        self.schema_version
    }
}

/// Les pièces d'un projet, empruntées : ce qui s'écrit quand elles ne sont
/// pas rassemblées dans un [`Project`].
///
/// Un projet ouvert ne l'est pas : sa timeline vit dans un
/// [`Editor`](svarog_timeline::Editor), qui la possède, et son index de
/// médias dans le service qui les importe. Les rassembler demanderait de
/// copier la timeline, et [`Timeline`] ne se copie pas — elle porte le
/// générateur d'identifiants, dont deux exemplaires serviraient les mêmes
/// valeurs. C'est donc cette vue-là qu'écrivent [`save`](crate::save) et
/// [`Autosave::record`](crate::Autosave::record) ; un [`Project`] s'y
/// convertit.
#[derive(Debug, Clone, Copy)]
pub struct ProjectParts<'a> {
    /// Nom, dates, logiciel qui l'écrit.
    pub metadata: &'a ProjectMeta,
    /// Le montage.
    pub timeline: &'a Timeline,
    /// Ce que les clips désignent par identifiant.
    pub media: &'a MediaIndex,
    /// Les termes que la traduction ne touche pas ; `None` : aucun.
    pub glossary: Option<&'a Glossary>,
    /// Les pistes de sous-titres attachées, une par langue.
    pub subtitles: &'a BTreeMap<LanguageTag, SubtitleTrack>,
    /// Réglages du projet.
    pub settings: &'a ProjectSettings,
}

impl<'a> From<&'a Project> for ProjectParts<'a> {
    fn from(project: &'a Project) -> Self {
        Self {
            metadata: &project.metadata,
            timeline: &project.timeline,
            media: &project.media,
            glossary: project.glossary.as_ref(),
            subtitles: &project.subtitles,
            settings: &project.settings,
        }
    }
}

/// Ce que le fichier dit de lui-même.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProjectMeta {
    /// Nom du projet, tel que l'utilisateur le donne.
    pub name: String,
    /// Secondes depuis l'époque Unix à la création.
    pub created_at: u64,
    /// Secondes depuis l'époque Unix à la dernière écriture.
    pub modified_at: u64,
    /// Version du logiciel qui a écrit le fichier en dernier. Indicative :
    /// c'est `schema_version` qui dit ce que le fichier contient.
    pub app_version: String,
}

/// Réglages du projet : ce que la localisation lit avant de commencer.
#[derive(Debug, Clone, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct ProjectSettings {
    /// Langue parlée dans les médias ; `None` : à détecter.
    pub source_language: Option<LanguageTag>,
    /// Langue de la version localisée ; `None` : pas encore choisie.
    pub target_language: Option<LanguageTag>,
}
