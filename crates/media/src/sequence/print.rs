//! L'empreinte d'une suite d'images : la même [`MediaFingerprint`] qu'un
//! fichier, pour que l'index, le cache et le dédoublonnage n'aient pas à
//! savoir ce qu'est une suite.
//!
//! Un épisode de deux minutes à 24 i/s fait 2 880 images de 1080 × 1920,
//! quelques gigaoctets de PNG : tout hacher coûterait des secondes à
//! chaque import, comme un master entier (`crate::fingerprint`). On lit
//! donc, comme pour un fichier, ce qui change quand le contenu change, et
//! rien d'autre :
//!
//! - `size` : la somme des tailles ;
//! - `head` : la liste des tailles, image par image, dans l'ordre des
//!   numéros, avec le premier numéro et le premier mébioctet de la
//!   première image. Un PNG compressé change de taille dès qu'un pixel
//!   change, si bien que la liste voit presque toute image refaite ;
//! - `tail` : le dernier mébioctet de la dernière image, et les premiers
//!   64 Kio de huit images réparties dans la suite ;
//! - `duration` : le compte à la cadence.
//!
//! Soit un appel de métadonnées par image et environ 2,5 Mio lus, quel que
//! soit le nombre d'images. **Les dates n'en font pas partie** : une copie
//! de la suite ailleurs — un projet qui voyage, un disque recopié — prend
//! d'autres dates et reste le même média, comme un fichier copié
//! (`service.rs`). L'angle mort est celui des fichiers, en plus large :
//! une image refaite à la même taille et hors des échantillons.

use std::fs::File;
use std::io::{self, Read, Seek, SeekFrom};
use std::path::Path;

use svarog_timeline::Timecode;

use crate::domain::{Error, MediaFingerprint};

use super::Listing;

/// Octets lus aux deux bouts de la suite : un mébioctet, comme un fichier.
const WINDOW: u64 = 1 << 20;

/// Octets lus en tête de chaque échantillon.
const SAMPLE: u64 = 64 << 10;

/// Images échantillonnées dans la suite, en plus de ses deux bouts.
const SAMPLES: u32 = 8;

/// L'empreinte de la suite `listing`, dont la durée est `duration`.
///
/// # Errors
///
/// [`Error::Unreadable`] si une image lue ne s'ouvre pas ou a changé
/// pendant la lecture ; [`Error::NotFound`] pour une suite vide, qu'un
/// [`Listing`] n'est jamais.
pub(crate) fn fingerprint(
    listing: &Listing,
    duration: Timecode,
) -> Result<MediaFingerprint, Error> {
    let count = u32::try_from(listing.sizes.len()).unwrap_or(u32::MAX);
    let last = count.checked_sub(1).ok_or_else(|| Error::NotFound {
        path: listing.dir.clone(),
    })?;
    let mut head = blake3::Hasher::new();
    head.update(&listing.first.to_le_bytes());
    for size in &listing.sizes {
        head.update(&size.to_le_bytes());
    }
    feed(&mut head, &listing.image(0), Window::Head(WINDOW))?;
    let mut tail = blake3::Hasher::new();
    feed(&mut tail, &listing.image(last), Window::Tail(WINDOW))?;
    for rank in (1..=SAMPLES).map(|k| spread(k, last)) {
        feed(&mut tail, &listing.image(rank), Window::Head(SAMPLE))?;
    }
    Ok(MediaFingerprint {
        size: listing.sizes.iter().sum(),
        head: head.finalize().into(),
        tail: tail.finalize().into(),
        duration,
    })
}

/// Le rang du `k`-ième échantillon sur `last + 1` images, réparti
/// également entre les deux bouts.
fn spread(k: u32, last: u32) -> u32 {
    let rank = u64::from(k) * u64::from(last) / u64::from(SAMPLES + 1);
    u32::try_from(rank).unwrap_or(last)
}

/// Ce qu'on lit d'une image : ses `n` premiers octets, ou ses `n`
/// derniers — l'image entière si elle est plus courte.
#[derive(Clone, Copy)]
enum Window {
    Head(u64),
    Tail(u64),
}

fn feed(hasher: &mut blake3::Hasher, image: &Path, window: Window) -> Result<(), Error> {
    let fail = |source| Error::Unreadable {
        path: image.to_path_buf(),
        source,
    };
    let mut file = File::open(image).map_err(fail)?;
    let size = file.metadata().map_err(fail)?.len();
    let (offset, len) = match window {
        Window::Head(n) => (0, n.min(size)),
        Window::Tail(n) => (size - n.min(size), n.min(size)),
    };
    file.seek(SeekFrom::Start(offset)).map_err(fail)?;
    let read = io::copy(&mut file.by_ref().take(len), hasher).map_err(fail)?;
    if read != len {
        let detail = format!("{len} octets attendus à l'octet {offset}, {read} lus");
        return Err(fail(io::Error::new(io::ErrorKind::UnexpectedEof, detail)));
    }
    Ok(())
}
