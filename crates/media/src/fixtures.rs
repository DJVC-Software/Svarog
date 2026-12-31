//! Un exemplaire de chaque variante d'[`Error`] : ce sur quoi la table des
//! codes du serveur MCP (ADR 0007) se prouve exhaustive.
//!
//! Derrière la feature `fixtures`, ou en test du crate : du code de test
//! dans la bibliothèque, compilé sur demande seulement, comme les
//! exemplaires de `project` (SV-141) et les timelines de référence de
//! `timeline` (SV-045, docs/INGENIERIE.md § 3.4). Une variante nouvelle
//! prend son exemplaire ici, dans la liste de sa famille.
//!
//! La liste est bâtie par concaténation, donc rien dans ce fichier ne dit
//! qu'elle est complète : ce qui le dit est un `match` sans joker côté
//! serveur, `rank` de `mcp/src/error/media/tests.rs`, avec le décompte des
//! variantes. Une variante nouvelle n'y compile pas sans son rang, et la
//! suite échoue tant qu'elle n'a pas son exemplaire ici.
//!
//! Aucun chemin d'exemplaire n'est absolu : le message d'un refus se lit
//! dans un test, et un chemin de poste y ferait entrer la machine qui l'a
//! écrit.

use std::io;
use std::path::PathBuf;

use svarog_timeline::{Error as TimelineError, IdGen, MediaId, Timecode};

use crate::domain::{Digest, Error, MediaFingerprint};

/// Un exemplaire de chaque variante d'[`Error`], par famille : ce qui
/// empêche de lire un média, ce que l'index refuse, ce qui empêche
/// d'écrire ce qu'un adaptateur produit.
///
/// # Errors
///
/// Celle du domaine du temps : les exemplaires qui nomment une durée ou un
/// identifiant les tirent par les écritures du domaine au lieu de les
/// contourner.
pub fn errors() -> Result<Vec<Error>, TimelineError> {
    let mut samples = read_samples();
    samples.extend(index_samples()?);
    samples.extend(write_samples());
    Ok(samples)
}

/// Ce qui empêche de décrire un média : il n'est pas là, il ne se lit pas,
/// le moteur n'en fait rien, la sonde a dépassé son délai, une suite
/// d'images a un trou.
fn read_samples() -> Vec<Error> {
    vec![
        Error::NotFound {
            path: PathBuf::from("clip.mp4"),
        },
        Error::Unreadable {
            path: PathBuf::from("clip.mp4"),
            source: io::Error::other("moov atom not found"),
        },
        Error::Unsupported {
            path: PathBuf::from("notes.txt"),
            reason: "ni vidéo ni audio".to_owned(),
        },
        Error::Timeout {
            path: PathBuf::from("clip.mp4"),
        },
        Error::SequenceGap {
            path: PathBuf::from("frames/%05d.png"),
            missing: 17,
        },
    ]
}

/// Ce que l'index refuse : relier un fichier qui n'a pas le contenu du
/// média, un identifiant qu'il ne connaît pas, un générateur épuisé, un
/// média qu'un clip nomme encore.
fn index_samples() -> Result<Vec<Error>, TimelineError> {
    let mut ids = IdGen::new();
    let id: MediaId = ids.fresh()?;
    let expected = print(Timecode::new(10, 1)?, 3_000_000);
    let found = print(Timecode::new(10, 1)?, 2_999_999);
    Ok(vec![
        Error::FingerprintMismatch {
            id,
            path: PathBuf::from("deplace.mp4"),
            expected: Box::new(expected),
            found: Box::new(found),
        },
        Error::UnknownMedia { id },
        Error::IdsExhausted {
            path: PathBuf::from("clip.mp4"),
            source: TimelineError::IdsExhausted,
        },
        Error::Referenced {
            id,
            path: PathBuf::from("clip.mp4"),
        },
    ])
}

/// Ce qui empêche de rendre ou d'écrire ce qu'un adaptateur produit : une
/// trame de la mauvaise longueur, une sortie qui ne s'écrit pas, et
/// l'import qui enveloppe l'un comme l'autre.
fn write_samples() -> Vec<Error> {
    vec![
        Error::FrameSize {
            expected: 8_294_400,
            found: 8_294_396,
        },
        Error::Unwritable {
            path: PathBuf::from("cache/0aad/proxy-540.tmp.mp4"),
            source: io::Error::other("disque plein"),
        },
        Error::Import {
            path: PathBuf::from("clip.mp4"),
            source: Box::new(Error::NotFound {
                path: PathBuf::from("clip.mp4"),
            }),
        },
    ]
}

/// Une empreinte d'exemplaire : deux condensés calculés sur des octets
/// écrits ici, jamais lus d'un fichier du poste.
fn print(duration: Timecode, size: u64) -> MediaFingerprint {
    MediaFingerprint {
        size,
        head: Digest::from(blake3::hash(b"premier mebioctet")),
        tail: Digest::from(blake3::hash(b"dernier mebioctet")),
        duration,
    }
}
