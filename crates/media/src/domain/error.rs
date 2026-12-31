//! Ce qui empêche de décrire, d'identifier, de retrouver ou de retirer un
//! média (docs/INGENIERIE.md § 2.4). Chaque variante nomme ce qu'elle
//! refuse : le chemin, et l'identifiant quand l'index (`index.rs`) est en
//! cause. [`Error::Import`] enveloppe tout ce qui fait échouer un import
//! (`service.rs`) : une erreur du cache nomme le fichier qu'il écrivait,
//! pas le média qu'on importait ; l'enveloppe le rend.

use std::io;
use std::path::PathBuf;

use svarog_timeline::MediaId;

use super::MediaFingerprint;

/// Ce qui empêche de décrire un média, de le retrouver dans l'index, ou
/// de l'importer.
#[derive(Debug, thiserror::Error)]
pub enum Error {
    /// Le chemin ne désigne aucun fichier.
    #[error("média {} introuvable", path.display())]
    NotFound {
        /// Chemin demandé.
        path: PathBuf,
    },
    /// Le fichier existe mais ne se lit pas jusqu'au bout : droits, tronqué,
    /// corrompu.
    #[error("lire le média {} : {source}", path.display())]
    Unreadable {
        /// Chemin demandé.
        path: PathBuf,
        /// Détail, du système ou de l'adaptateur.
        source: io::Error,
    },
    /// Le fichier se lit, mais le moteur n'en fait rien.
    #[error("média {} non pris en charge : {reason}", path.display())]
    Unsupported {
        /// Chemin demandé.
        path: PathBuf,
        /// Ce qui manque ou ce qui est refusé.
        reason: String,
    },
    /// Une suite d'images a un trou : l'image `missing` manque entre la
    /// première et la dernière (SV-433). Lue telle quelle, ffmpeg
    /// s'arrêterait au trou, et la suite serait plus courte que comptée.
    #[error("suite d'images {} : l'image n° {missing} manque", path.display())]
    SequenceGap {
        /// Motif de la suite.
        path: PathBuf,
        /// Numéro de la première image absente.
        missing: u32,
    },
    /// Le processus qui lisait le média — sonde, décodage, extraction — a
    /// dépassé son délai.
    #[error("lire le média {} : délai dépassé", path.display())]
    Timeout {
        /// Chemin demandé.
        path: PathBuf,
    },
    /// Le fichier proposé pour relier un média de l'index n'a pas son
    /// contenu : autre taille, autres bouts, ou pas la durée sondée.
    ///
    /// Les deux empreintes sont en boîte : à 88 octets chacune, elles
    /// feraient de tout `Result` du crate un transfert de plus de 200 octets
    /// (`clippy::result_large_err`), pour une variante que seul `relink`
    /// rend.
    #[error(
        "relier le média {id:?} à {} : empreinte {expected} attendue, {found} trouvée",
        path.display()
    )]
    FingerprintMismatch {
        /// Média de l'index qu'on voulait relier.
        id: MediaId,
        /// Chemin refusé.
        path: PathBuf,
        /// Empreinte que l'index garde pour ce média.
        expected: Box<MediaFingerprint>,
        /// Empreinte du fichier proposé.
        found: Box<MediaFingerprint>,
    },
    /// L'index ne connaît aucun média sous cet identifiant.
    #[error("média {id:?} inconnu de l'index")]
    UnknownMedia {
        /// Identifiant demandé.
        id: MediaId,
    },
    /// Le générateur d'identifiants du projet n'en a plus : le média sondé
    /// ne reçoit aucun [`MediaId`] et n'entre pas dans l'index.
    #[error("identifier le média {} : {source}", path.display())]
    IdsExhausted {
        /// Chemin demandé.
        path: PathBuf,
        /// Refus du domaine timeline.
        source: svarog_timeline::Error,
    },
    /// Le tampon d'une trame n'a pas la longueur que dictent ses dimensions
    /// et son format : l'adaptateur a lu trop peu, ou trop, d'octets.
    #[error("trame : {expected} octets attendus, {found} reçus")]
    FrameSize {
        /// Longueur qu'imposent dimensions et format ([`crate::FrameLayout::byte_len`]).
        expected: usize,
        /// Longueur du tampon reçu.
        found: usize,
    },
    /// Ce qu'un adaptateur produit — extrait audio, proxy, vignette — ne
    /// s'écrit pas là où on le lui demande : droits, disque plein, chemin
    /// occupé par autre chose qu'un répertoire.
    #[error("écrire {} : {source}", path.display())]
    Unwritable {
        /// Chemin de sortie refusé.
        path: PathBuf,
        /// Détail du système.
        source: io::Error,
    },
    /// L'import du média en `path` a échoué : à la sonde, à l'empreinte, à
    /// l'entrée dans l'index, ou en produisant son proxy ou sa vignette.
    /// L'entrée, si elle est déjà dans l'index, y reste : réimporter
    /// reprend là où c'est tombé, sans consommer d'identifiant.
    #[error("importer le média {} : {source}", path.display())]
    Import {
        /// Chemin demandé.
        path: PathBuf,
        /// Ce qui a échoué, avec son propre chemin quand il diffère.
        source: Box<Error>,
    },
    /// Le média est encore référencé — par un clip de la timeline — et ne
    /// se retire pas tant qu'il l'est.
    #[error("retirer le média {id:?} ({}) : encore référencé", path.display())]
    Referenced {
        /// Média qu'on voulait retirer.
        id: MediaId,
        /// Son chemin dans l'index.
        path: PathBuf,
    },
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;

    use svarog_timeline::{IdGen, Timecode};

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    #[test]
    fn messages_name_the_path_and_the_cause() {
        let path = PathBuf::from("clip.mp4");
        assert_eq!(
            Error::NotFound { path: path.clone() }.to_string(),
            "média clip.mp4 introuvable"
        );
        assert_eq!(
            Error::Unreadable {
                path: path.clone(),
                source: io::Error::other("moov atom not found"),
            }
            .to_string(),
            "lire le média clip.mp4 : moov atom not found"
        );
        assert_eq!(
            Error::Unsupported {
                path: path.clone(),
                reason: "ni vidéo ni audio".to_owned(),
            }
            .to_string(),
            "média clip.mp4 non pris en charge : ni vidéo ni audio"
        );
        assert_eq!(
            Error::Timeout { path }.to_string(),
            "lire le média clip.mp4 : délai dépassé"
        );
        assert_eq!(
            Error::Unwritable {
                path: PathBuf::from("cache/clip.wav"),
                source: io::Error::other("disque plein"),
            }
            .to_string(),
            "écrire cache/clip.wav : disque plein"
        );
    }

    #[test]
    fn index_messages_name_the_identifier_and_the_fingerprints() -> TestResult {
        let mut ids = IdGen::new();
        let id: MediaId = ids.fresh()?;
        let expected = MediaFingerprint {
            size: 3,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration: Timecode::new(90, 1)?,
        };
        let found = MediaFingerprint {
            size: 4,
            ..expected
        };
        assert_eq!(
            Error::FingerprintMismatch {
                id,
                path: PathBuf::from("moved.mp4"),
                expected: Box::new(expected),
                found: Box::new(found),
            }
            .to_string(),
            format!(
                "relier le média MediaId(0) à moved.mp4 : empreinte {expected} attendue, {found} trouvée"
            )
        );
        assert_eq!(
            Error::UnknownMedia { id }.to_string(),
            "média MediaId(0) inconnu de l'index"
        );
        assert_eq!(
            Error::IdsExhausted {
                path: PathBuf::from("clip.mp4"),
                source: svarog_timeline::Error::IdsExhausted,
            }
            .to_string(),
            "identifier le média clip.mp4 : identifiants épuisés"
        );
        Ok(())
    }

    #[test]
    fn a_referenced_media_names_its_identifier_and_its_path() -> TestResult {
        let mut ids = IdGen::new();
        let id: MediaId = ids.fresh()?;
        assert_eq!(
            Error::Referenced {
                id,
                path: PathBuf::from("clip.mp4"),
            }
            .to_string(),
            "retirer le média MediaId(0) (clip.mp4) : encore référencé"
        );
        Ok(())
    }

    #[test]
    fn an_import_error_names_the_media_then_what_failed_and_exposes_it_as_source() {
        let failed = Error::Import {
            path: PathBuf::from("clip.mp4"),
            source: Box::new(Error::Unwritable {
                path: PathBuf::from("cache/0aad/proxy-540.tmp.mp4"),
                source: io::Error::other("disque plein"),
            }),
        };
        assert_eq!(
            failed.to_string(),
            "importer le média clip.mp4 : écrire cache/0aad/proxy-540.tmp.mp4 : disque plein"
        );
        assert!(
            failed
                .source()
                .is_some_and(|cause| cause.to_string().starts_with("écrire cache/0aad/")),
            "{failed}"
        );
    }

    #[test]
    fn unreadable_and_ids_exhausted_expose_their_source_and_the_others_have_none() {
        let path = PathBuf::from("clip.mp4");
        let unreadable = Error::Unreadable {
            path: path.clone(),
            source: io::Error::from(io::ErrorKind::PermissionDenied),
        };
        assert!(
            unreadable
                .source()
                .is_some_and(|cause| cause.to_string().contains("permission denied")),
            "{unreadable}"
        );
        let exhausted = Error::IdsExhausted {
            path: path.clone(),
            source: svarog_timeline::Error::IdsExhausted,
        };
        assert!(
            exhausted
                .source()
                .is_some_and(|cause| cause.to_string() == "identifiants épuisés"),
            "{exhausted}"
        );
        assert!(Error::NotFound { path: path.clone() }.source().is_none());
        assert!(Error::Timeout { path }.source().is_none());
    }
}
