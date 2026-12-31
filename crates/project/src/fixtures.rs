//! Le matériel d'épreuve de ce domaine : un exemplaire de chaque variante
//! d'[`Error`], ce sur quoi la table des codes du serveur MCP (ADR 0007) se
//! prouve exhaustive, et le double du port de résolution des médias
//! ([`Resolutions`]), sans quoi l'aller-retour OTIO de SV-117 ne serait
//! jouable ni sans réseau ni sans média sur le disque.
//!
//! Derrière la feature `fixtures`, ou en test du crate : du code de test
//! dans la bibliothèque, compilé sur demande seulement, comme les timelines
//! de référence de `timeline` (SV-045, docs/INGENIERIE.md § 3.4). Une
//! variante nouvelle prend son exemplaire ici, dans la liste de sa famille.
//!
//! La liste est bâtie par concaténation, donc rien dans ce fichier ne dit
//! qu'elle est complète : ce qui le dit est un `match` sans joker côté
//! serveur, `rank` de `mcp/src/error/project/tests.rs`, avec le décompte
//! des variantes. Une variante nouvelle n'y compile pas sans son rang, et
//! la suite échoue tant qu'elle n'a pas son exemplaire ici.
//!
//! Aucun chemin d'exemplaire n'est absolu : le message d'un refus se lit
//! dans un test, et un chemin de poste y ferait entrer la machine qui l'a
//! écrit.

use std::io;
use std::path::PathBuf;

use serde::de::Error as _;
use svarog_timeline::{Error as TimelineError, IdGen, MediaId, Timecode, TrackId};

use crate::domain::CURRENT_SCHEMA;
use crate::error::Error;

mod resolver;

pub use resolver::Resolutions;

/// Un exemplaire de chaque variante d'[`Error`], par famille : ce que le
/// fichier refuse, ce que la session refuse, ce qu'un autre domaine refuse,
/// ce que la version du schéma refuse, ce que l'export OTIO refuse, ce que
/// la lecture d'un OTIO refuse.
///
/// # Errors
///
/// Celle du domaine du temps : deux exemplaires nomment un identifiant et
/// un instant, que la fixture tire par les écritures du domaine au lieu de
/// les contourner.
pub fn errors() -> Result<Vec<Error>, TimelineError> {
    let mut samples = file_samples();
    samples.extend(session_samples());
    samples.extend(foreign_samples());
    samples.extend(schema_samples());
    samples.extend(otio_export_samples()?);
    samples.extend(otio_import_samples());
    Ok(samples)
}

/// Une erreur de `serde_json` construite sans analyseur : `Error::custom`
/// est la voie que `serde` laisse à qui n'a pas de texte fautif sous la
/// main, et elle donne le même type que la relecture d'un fichier.
fn json_error(message: &str) -> serde_json::Error {
    serde_json::Error::custom(message)
}

/// Ce que le fichier refuse : le lire, l'écrire, effacer sa sauvegarde
/// automatique.
fn file_samples() -> Vec<Error> {
    vec![
        Error::Unreadable {
            path: PathBuf::from("projet.svarog"),
            source: io::Error::from(io::ErrorKind::NotFound),
        },
        Error::Unwritable {
            path: PathBuf::from("projet.svarog.tmp"),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        },
        Error::Unremovable {
            path: PathBuf::from("projet.autosave.svarog"),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        },
    ]
}

/// Ce que la session refuse : un fichier tenu ailleurs, aucun projet
/// ouvert, un projet déjà ouvert ici, un média que l'appelant ne borne
/// pas, un texte de sous-titres qui n'est pas du `SubRip`.
fn session_samples() -> Vec<Error> {
    vec![
        Error::Locked {
            by_pid: Some(4_242),
            since: Some(1_700_000_000),
        },
        Error::NoProject,
        Error::AlreadyOpen {
            path: PathBuf::from("projet.svarog"),
        },
        Error::MediaOutsideBounds,
        Error::InvalidSubtitles {
            line: Some(3),
            reason: "numéro de sous-titre attendu".to_owned(),
        },
    ]
}

/// Ce qu'un autre domaine refuse, enveloppé : une règle du montage, un
/// média qui ne s'importe pas.
fn foreign_samples() -> Vec<Error> {
    vec![
        Error::Command {
            source: TimelineError::ZeroDenominator,
        },
        Error::Media {
            source: svarog_media::Error::NotFound {
                path: PathBuf::from("media/absent.mp4"),
            },
        },
    ]
}

/// Ce que le texte et sa version de schéma refusent.
fn schema_samples() -> Vec<Error> {
    vec![
        Error::Json {
            source: json_error("champ « timeline » manquant"),
        },
        Error::NotAnObject,
        Error::SchemaBeforeFirst { found: 0 },
        Error::SchemaTooNew {
            found: CURRENT_SCHEMA + 1,
            supported: CURRENT_SCHEMA,
        },
        Error::Migration {
            from: 1,
            to: 2,
            source: json_error("champ « tracks » manquant"),
        },
    ]
}

/// Ce que l'export OTIO refuse : un instant, une place sur la piste, un
/// chemin de média.
fn otio_export_samples() -> Result<Vec<Error>, TimelineError> {
    let mut ids = IdGen::new();
    let track: TrackId = ids.fresh()?;
    let media: MediaId = ids.fresh()?;
    Ok(vec![
        Error::OtioTime {
            source: TimelineError::ZeroSpeed,
        },
        Error::OtioMisplaced {
            track,
            at: Timecode::new(2, 1)?,
        },
        Error::OtioRelativeMedia {
            id: media,
            path: PathBuf::from("media/plan.mp4"),
        },
        Error::OtioMediaPath {
            id: media,
            path: PathBuf::from("media/plan.mp4"),
        },
    ])
}

/// Ce que la lecture d'un texte OTIO refuse : une racine qui n'est pas une
/// timeline, un objet d'un schéma plus récent que celui qui est lu, un champ
/// absent, un nombre qui n'est aucune fraction, un temps que le domaine
/// rejette.
///
/// Les deux `at` sont des endroits dans le document, jamais des chemins du
/// disque : c'est la règle de ces refus, et ces exemplaires sont ce qui la
/// montre à qui lit la table des codes.
fn otio_import_samples() -> Vec<Error> {
    vec![
        Error::OtioNotATimeline {
            found: "Stack.1".to_owned(),
        },
        Error::OtioSchemaTooNew {
            at: "tracks.children[0]".to_owned(),
            schema: "Clip".to_owned(),
            found: 3,
            supported: 2,
        },
        Error::OtioField {
            at: "tracks.children[0].children[1]".to_owned(),
            source: json_error("champ « source_range » manquant"),
        },
        Error::OtioInexactTime {
            at: "tracks.children[0].children[1].source_range.duration.rate".to_owned(),
            number: 0.854_545_455_172_413_8,
        },
        Error::OtioImportTime {
            at: "tracks.children[0].children[1].effects[0].time_scalar".to_owned(),
            source: TimelineError::ZeroSpeed,
        },
    ]
}
