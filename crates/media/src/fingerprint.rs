//! Identité d'un média par son contenu, jamais par son chemin : un fichier
//! déplacé ou renommé reste le même média, l'index (SV-053) le retrouve et
//! le cache (SV-056) garde ses proxys.
//!
//! L'empreinte ne hache pas le fichier entier. Un master 4K pèse vingt
//! gigaoctets : une minute sur un SSD, dix sur un NAS, à chaque import et à
//! chaque relien, et un projet en compte des dizaines. Elle lit le premier
//! et le dernier mébioctet — deux mébioctets quelle que soit la taille,
//! quelques millisecondes — et y joint la taille et la durée sondée. Cela
//! distingue deux fichiers différents, un fichier tronqué (taille et fin
//! changent), un réencodage ou un remultiplexage (en-têtes, index et durée
//! changent), une corruption à l'un des bouts. Cela ne voit pas une
//! modification strictement au milieu, à longueur et durée égales : c'est
//! le prix accepté, documenté ici et fixé par un test.
//!
//! La durée n'est pas sondée ici : elle arrive de [`crate::Prober`], qui
//! l'a déjà, et l'empreinte ne dépend d'aucun port. Elle fait partie de
//! l'identité parce que c'est elle qui borne les clips
//! ([`svarog_timeline::MediaRef::duration`]) : deux fichiers aux mêmes bouts
//! mais de durées différentes ne sont pas le même média pour la timeline.

use std::fmt;
use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use svarog_timeline::Timecode;

use crate::domain::fingerprint::reduced;
use crate::domain::{Digest, Error, MediaFingerprint};

/// Octets hachés à chaque bout : un mébioctet.
const WINDOW: u64 = 1 << 20;

/// Octets du nom court : 64 bits, assez pour distinguer les médias d'un
/// projet, assez court pour un nom de fichier.
const SHORT_BYTES: usize = 8;

/// Empreinte du fichier en `path`, dont la sonde a rendu `duration`.
///
/// # Errors
///
/// [`Error::NotFound`] si `path` ne désigne rien ; [`Error::Unreadable`]
/// s'il ne s'ouvre pas ou ne se lit pas jusqu'au bout — droits, répertoire,
/// fichier raccourci pendant la lecture.
pub fn fingerprint(path: &Path, duration: Timecode) -> Result<MediaFingerprint, Error> {
    let fail = |source| io_error(path, source);
    let mut file = File::open(path).map_err(fail)?;
    let size = file.metadata().map_err(fail)?.len();
    let window = size.min(WINDOW);
    let head = digest_at(&mut file, 0, window).map_err(fail)?;
    let tail = digest_at(&mut file, size - window, window).map_err(fail)?;
    Ok(MediaFingerprint {
        size,
        head,
        tail,
        duration,
    })
}

/// Hache `len` octets à partir de `offset` ; moins que `len` est une fin
/// de fichier inattendue, le fichier a changé sous la lecture.
fn digest_at(file: &mut File, offset: u64, len: u64) -> io::Result<Digest> {
    file.seek(SeekFrom::Start(offset))?;
    let mut hasher = blake3::Hasher::new();
    hasher.update_reader(file.by_ref().take(len))?;
    let read = hasher.count();
    if read != len {
        return Err(io::Error::new(
            io::ErrorKind::UnexpectedEof,
            format!("{len} octets attendus à l'octet {offset}, {read} lus"),
        ));
    }
    Ok(hasher.finalize().into())
}

/// `NotFound` quand le chemin ne désigne rien, `Unreadable` pour tout le
/// reste, répertoire compris : il existe, mais ne se lit pas.
fn io_error(path: &Path, source: io::Error) -> Error {
    let path = path.to_path_buf();
    if source.kind() == io::ErrorKind::NotFound {
        Error::NotFound { path }
    } else {
        Error::Unreadable { path, source }
    }
}

/// Nom court pour un fichier de cache (SV-056) : seize chiffres
/// hexadécimaux, les huit premiers octets d'un BLAKE3 des quatre champs.
/// Il change avec chacun d'eux, pas avec la base de temps de la durée, que
/// l'égalité ignore aussi.
impl fmt::Display for MediaFingerprint {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let summary = self.summary();
        for byte in summary.iter().take(SHORT_BYTES) {
            write!(f, "{byte:02x}")?;
        }
        Ok(())
    }
}

impl MediaFingerprint {
    /// BLAKE3 des quatre champs sous forme canonique : entiers en
    /// petit-boutiste, durée réduite. Tous de largeur fixe, donc sans
    /// séparateur ni longueur.
    fn summary(&self) -> [u8; 32] {
        let duration = reduced(self.duration);
        let mut hasher = blake3::Hasher::new();
        hasher.update(&self.size.to_le_bytes());
        hasher.update(self.head.as_ref());
        hasher.update(self.tail.as_ref());
        hasher.update(&duration.num().to_le_bytes());
        hasher.update(&duration.den().get().to_le_bytes());
        hasher.finalize().into()
    }
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::num::NonZeroU32;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Vecteur de test publié par BLAKE3 : le condensé de l'entrée vide.
    const EMPTY: &str = "af1349b9f5f9a1a6a0404dea36dcc9499bcb25c9adc112b7cc9a93cae41f3262";

    fn sample() -> Result<MediaFingerprint, Box<dyn StdError>> {
        Ok(MediaFingerprint {
            size: 3,
            head: EMPTY.parse()?,
            tail: EMPTY.parse()?,
            duration: Timecode::new(90, 1)?,
        })
    }

    #[test]
    fn the_short_name_is_sixteen_hex_digits_and_does_not_move() -> TestResult {
        let name = sample()?.to_string();
        assert_eq!(name.len(), 16);
        assert!(name.bytes().all(|c| c.is_ascii_hexdigit()), "{name}");
        // Un nom qui bouge invalide tous les caches : la valeur est fixée.
        assert_eq!(name, "0aad407564b2060f");
        Ok(())
    }

    #[test]
    fn equal_fingerprints_in_different_time_bases_share_a_name() -> TestResult {
        let base = sample()?;
        let rescaled = MediaFingerprint {
            duration: base
                .duration
                .rescale(NonZeroU32::new(48_000).ok_or("base nulle")?)?,
            ..base
        };
        assert_eq!(format!("{:?}", rescaled.duration), "4320000/48000");
        assert_eq!(rescaled, base);
        assert_eq!(rescaled.to_string(), base.to_string());
        Ok(())
    }

    #[test]
    fn each_field_changes_the_name() -> TestResult {
        let base = sample()?;
        let other = Digest::from(blake3::hash(b"x"));
        let variants = [
            MediaFingerprint { size: 4, ..base },
            MediaFingerprint {
                head: other,
                ..base
            },
            MediaFingerprint {
                tail: other,
                ..base
            },
            MediaFingerprint {
                duration: Timecode::new(91, 1)?,
                ..base
            },
        ];
        let mut names: Vec<String> = variants.iter().map(ToString::to_string).collect();
        names.push(base.to_string());
        names.sort();
        names.dedup();
        assert_eq!(names.len(), 5, "{names:?}");
        Ok(())
    }

    #[test]
    fn serializes_with_hex_digests_and_a_rational_duration() -> TestResult {
        let base = sample()?;
        let json = serde_json::to_string(&base)?;
        assert_eq!(
            json,
            format!(
                "{{\"size\":3,\"head\":\"{EMPTY}\",\"tail\":\"{EMPTY}\",\"duration\":\"90/1\"}}"
            )
        );
        assert_eq!(serde_json::from_str::<MediaFingerprint>(&json)?, base);
        Ok(())
    }
}
