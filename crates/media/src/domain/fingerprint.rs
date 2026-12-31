//! Identité d'un média par son contenu : taille, BLAKE3 des deux bouts et
//! durée sondée. Le calcul (lecture du fichier, hachage) vit hors du domaine,
//! dans `crate::fingerprint` ; ici, seulement la valeur et sa règle d'égalité.

use serde::{Deserialize, Serialize};
use svarog_timeline::Timecode;

use super::Digest;

/// Identité d'un média par son contenu.
///
/// Deux empreintes égales désignent le même média, où qu'il soit sur le
/// disque. Sérialisée, c'est la taille en entier, les deux condensés en
/// hexadécimal et la durée en `"num/den"`. `Display` donne un nom court
/// pour un fichier de cache.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash, Serialize, Deserialize)]
#[cfg_attr(feature = "schema", derive(schemars::JsonSchema))]
pub struct MediaFingerprint {
    /// Taille du fichier, en octets.
    pub size: u64,
    /// BLAKE3 du premier mébioctet — du fichier entier s'il est plus court.
    pub head: Digest,
    /// BLAKE3 du dernier mébioctet — du fichier entier s'il est plus court,
    /// et `tail` vaut alors `head`.
    pub tail: Digest,
    /// Durée sondée ([`crate::MediaInfo::duration`]).
    pub duration: Timecode,
}

/// `Timecode` se compare par valeur : `24000/48000` et `1/2` sont la même
/// durée, donc la même empreinte, et doivent donner le même nom.
pub(crate) fn reduced(duration: Timecode) -> Timecode {
    match Timecode::new(duration.num(), duration.den().get()) {
        Ok(reduced) => reduced,
        // `new` ne refuse qu'un dénominateur nul, et `den` est un `NonZeroU32`.
        Err(_) => unreachable!("le dénominateur d'un Timecode n'est jamais nul"),
    }
}
