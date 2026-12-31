//! Le chargement : le fichier lu, jugé, migré et typé comme en JSON, la
//! timeline sans ses règles, puis tout ce qu'elle viole rapporté avec le
//! projet.
//!
//! Le texte passe par le même lecteur que
//! [`Project::from_json`](crate::Project::from_json) (`format::read`) :
//! racine, version, chaîne des migrations, typage depuis le texte quand
//! aucune étape ne joue. Ce qui change est le type qui se lit, [`Stored`],
//! le miroir du projet dont la timeline se relit par
//! [`Unvalidated`] : un fichier dont deux clips se chevauchent, ou dont un
//! lien nomme un clip absent, entre tel quel, et
//! [`Timeline::validate`] nomme chaque faute au lieu d'arrêter sur la
//! première. Le rapport est rendu avec le projet, jamais caché : un
//! fichier qui viole une règle est un état qui existe, sur lequel
//! l'appelant décide. Ce que la structure ne peut pas porter — deux pistes
//! sous un identifiant, un clip posé deux fois, un champ inconnu — reste
//! un refus, [`Error::Json`], comme en JSON.
//!
//! Les chemins de médias du fichier sont relatifs à son répertoire (ADR
//! 0005) : ils sont résolus contre lui (`paths.rs`) avant que quiconque
//! les lise, puis ceux qui ne désignent plus rien sont cherchés dans les
//! répertoires candidats (`relink.rs`). Ce qui n'a pas été retrouvé est
//! dans [`LoadReport::missing`] et n'empêche pas l'ouverture.
//!
//! **Ces chemins-là sont jugés avant tout accès disque.** Un fichier
//! `.svarog` est une entrée externe (docs/INGENIERIE.md § 7) : il nomme ce
//! qu'il veut, et un fichier déposé sous une racine autorisée n'autorise
//! pas ce qu'il nomme. Le [`PathGuard`] de l'appelant juge donc chaque
//! chemin **résolu**, avant `relink::search` — donc avant le premier
//! `is_file` —, et un seul média refusé refuse l'ouverture entière
//! ([`Error::MediaOutsideBounds`]). Deux conséquences voulues : rien n'est
//! sondé pour un chemin hors borne, et le refus ne dépend que de ce que le
//! fichier dit, jamais de ce que le disque porte — sans quoi l'ouverture
//! serait un oracle d'existence pour n'importe quel chemin absolu.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Deserializer};
use svarog_media::MediaIndex;
use svarog_speech::{Glossary, LanguageTag};
use svarog_timeline::{Timeline, Unvalidated, Violation};

use crate::domain::{Project, ProjectMeta, ProjectSettings};
use crate::error::Error;
use crate::format;
use crate::io::relink::MissingMedia;
use crate::io::{autosave, paths, relink};
use crate::migrations;
use crate::port::PathGuard;
use crate::subtitles::SubtitleTrack;

/// Ce que [`load`] rend : le projet, ce que sa timeline viole, les médias
/// qui manquent, et l'existence d'une sauvegarde automatique qu'un
/// plantage a laissée.
#[derive(Debug)]
pub struct LoadReport {
    /// Le projet, au schéma courant, sa timeline telle que le fichier la
    /// porte — y compris ce qu'elle viole.
    pub project: Project,
    /// Tout ce que la timeline viole, dans l'ordre de
    /// [`Timeline::validate`] ; vide pour un fichier écrit par [`save`].
    ///
    /// [`save`]: crate::save
    pub violations: Vec<Violation>,
    /// Vrai si `<nom>.autosave.svarog`, frère du fichier, a été écrit
    /// après lui : une sauvegarde explicite l'aurait effacé, donc il porte
    /// des commandes que le projet n'a pas. Le projet rendu reste celui du
    /// fichier ; reprendre la sauvegarde automatique, la montrer ou
    /// l'ignorer est à l'appelant, et [`Autosave::path`] la nomme.
    ///
    /// [`Autosave::path`]: crate::Autosave::path
    pub autosave_available: bool,
    /// Les médias qu'aucun répertoire candidat ne portait, dans l'ordre de
    /// leur identifiant ; vide pour un projet ouvert avec ses médias. Ceux
    /// qui ont été retrouvés ne sont pas ici : leur entrée porte déjà leur
    /// nouveau chemin. L'ouverture n'en dépend pas — un montage se lit,
    /// s'inspecte et se corrige sans ses fichiers ; c'est le rendu et
    /// l'aperçu qui les demandent.
    pub missing: Vec<MissingMedia>,
}

/// Lit le projet en `path` : le texte, sa version, ses migrations, ses
/// types, tout ce que sa timeline viole, ses médias retrouvés ou
/// rapportés manquants, et si une sauvegarde automatique plus récente que
/// lui l'attend à côté.
///
/// Les chemins de l'index sont résolus contre le répertoire de `path`
/// (ADR 0005, « Les chemins »), puis chaque média qui n'est pas là où il
/// dit être est cherché — par son nom, puis par son empreinte — dans le
/// répertoire du projet, son `media/` et les `media_dirs` que l'appelant
/// déclare (`relink.rs`). Un média retrouvé prend son nouveau chemin ;
/// les autres sont dans [`LoadReport::missing`].
///
/// # Errors
///
/// [`Error::Unreadable`] si le fichier ne se lit pas — absent,
/// inaccessible, pas de l'UTF-8 ; puis ce que
/// [`Project::from_json`] refuse, aux règles de la timeline près, qui
/// sont rapportées dans [`LoadReport::violations`] au lieu d'être
/// refusées : [`Error::NotAnObject`], [`Error::SchemaBeforeFirst`],
/// [`Error::SchemaTooNew`], [`Error::Migration`], [`Error::Json`]. Un
/// média introuvable, lui, n'est pas une erreur ;
/// [`Error::MediaOutsideBounds`] si `bounds` refuse le chemin résolu d'un
/// média, avant que ce chemin ne soit sondé.
pub fn load(
    path: &Path,
    media_dirs: &[PathBuf],
    bounds: &dyn PathGuard,
) -> Result<LoadReport, Error> {
    let text = fs::read_to_string(path).map_err(|source| Error::Unreadable {
        path: path.to_path_buf(),
        source,
    })?;
    let stored: Stored = format::read(&text, migrations::CHAIN)?;
    let mut project = stored.into_project();
    // Un fichier sans répertoire est dans le répertoire courant, contre
    // lequel ses chemins relatifs se lisent — comme à l'écriture.
    let project_dir = path.parent().unwrap_or(Path::new(""));
    project
        .media
        .rewrite_paths(|media| paths::resolved(media, project_dir));
    // Avant `relink::search`, qui sonde : un chemin hors borne ne doit pas
    // même dire s'il existe.
    if !bounded(&project.media, bounds) {
        return Err(Error::MediaOutsideBounds);
    }
    let missing = relink::search(&mut project.media, project_dir, media_dirs);
    let violations = project.timeline.validate();
    Ok(LoadReport {
        project,
        violations,
        autosave_available: autosave::is_newer_than(path),
        missing,
    })
}

/// Vrai si l'appelant autorise le chemin résolu de **chaque** média.
///
/// Pas d'accès disque : `allows` juge un chemin, et c'est tout ce dont la
/// décision dépend.
///
/// L'index des médias est le **seul** endroit où un fichier nomme un
/// chemin : celui des pistes de sous-titres se dérive de celui du projet
/// et de la langue (`io/sibling.rs`), et il n'y a donc pas un second site
/// à tenir ici.
fn bounded(media: &MediaIndex, bounds: &dyn PathGuard) -> bool {
    media.iter().all(|(_, entry)| bounds.allows(&entry.path))
}

/// Le projet tel que le fichier le porte, la timeline lue sans ses
/// règles : mêmes champs que [`Project`], mêmes noms, aucun de plus — un
/// champ inconnu est refusé ici comme là. Un champ ajouté au projet
/// s'ajoute ici, et l'aller-retour de `tests/io.rs` le rappelle.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Stored {
    /// Lue parce que le fichier la porte et que le miroir refuse une clé
    /// inconnue ; `format::read` l'a jugée et, s'il le fallait, migrée
    /// avant que ce type ne la voie.
    #[expect(dead_code, reason = "jugée par format::read avant le typage")]
    schema_version: u32,
    metadata: ProjectMeta,
    #[serde(deserialize_with = "unvalidated")]
    timeline: Timeline,
    media: MediaIndex,
    glossary: Option<Glossary>,
    /// Même visiteur que celui du projet : deux graphies d'une même
    /// étiquette se confondent à la remise en forme, et la dernière
    /// gagnerait en silence (`subtitles.rs`).
    #[serde(deserialize_with = "crate::subtitles::index")]
    subtitles: BTreeMap<LanguageTag, SubtitleTrack>,
    settings: ProjectSettings,
}

impl Stored {
    /// Le projet, au schéma courant : `format::read` refuse tout schéma
    /// au-delà et amène tout schéma passé jusqu'à lui.
    fn into_project(self) -> Project {
        let mut project = Project::new(self.metadata, self.timeline);
        project.media = self.media;
        project.glossary = self.glossary;
        project.subtitles = self.subtitles;
        project.settings = self.settings;
        project
    }
}

/// La timeline relue sans ses règles : ce que `validate` rapporterait
/// entre, ce que la structure ne peut pas porter est refusé, dans les
/// mots du domaine et situé dans le texte comme tout refus de serde.
fn unvalidated<'de, D: Deserializer<'de>>(deserializer: D) -> Result<Timeline, D::Error> {
    let stored = Unvalidated::deserialize(deserializer)?;
    Timeline::try_from(stored).map_err(serde::de::Error::custom)
}
