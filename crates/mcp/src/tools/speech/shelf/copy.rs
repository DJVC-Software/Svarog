//! Le déplacement d'un volume à l'autre : une copie sous un nom provisoire
//! à ce seul appel, renommée une fois entière.
//!
//! **Un provisoire à soi.** Le tour de parole ordonne les synthèses d'un
//! processus, pas celles de deux : deux serveurs ouverts sur deux projets
//! d'un même dossier rangent dans le même `voix/`, sous le même nom final.
//! Un provisoire fixe (`<nom>.partiel`) y serait écrit par les deux à la
//! fois — `fs::copy` rouvre sa destination en la tronquant —, et le
//! renommage de l'un publierait un fichier que l'autre écrit encore. Le
//! provisoire porte donc le processus et l'instant, et s'ouvre en
//! `create_new` : jamais un fichier déjà là.
//!
//! **Ce qui reste partagé entre deux processus** : le paiement. Chacun voit
//! la phrase absente sous son propre tour, et chacun la paie ; le dernier
//! renommage l'emporte, entier. Écart consigné (SV-148).
//!
//! **La copie est injectée** dans [`moved_by_copy`] : une copie qui
//! s'interrompt ne se provoque pas sur un vrai disque, et c'est ce cas-là
//! qui porte la règle du nom final.

use std::fs::{self, File};
use std::io;
use std::path::{Path, PathBuf};
use std::process;
use std::time::{SystemTime, UNIX_EPOCH};

/// Ce qui suit le nom final dans un nom provisoire.
const PARTIAL: &str = "partiel";

/// `from` déplacé sur `target` par `copy` : vers un nom provisoire, puis
/// renommé.
///
/// # Errors
///
/// Celle de la copie ou du renommage ; le provisoire est alors effacé, et
/// `from` reste en place.
pub(super) fn moved_by_copy(
    from: &Path,
    target: &Path,
    copy: impl FnOnce(&Path, &Path) -> io::Result<u64>,
) -> io::Result<()> {
    let partial = provisional(target);
    if let Err(error) = copy(from, &partial).and_then(|_| fs::rename(&partial, target)) {
        // Ce qui reste du provisoire ne porte pas le nom final : son
        // effacement est un ménage, et son échec n'ajoute rien au refus.
        let _ = fs::remove_file(&partial);
        return Err(error);
    }
    // Le rendu est copié ; ce qui reste au cache n'est qu'un doublon,
    // qu'un échec ici laisse sans rien fausser.
    let _ = fs::remove_file(from);
    Ok(())
}

/// `<nom final>.partiel-<processus>-<instant>`.
pub(super) fn provisional(target: &Path) -> PathBuf {
    // Une horloge d'avant 1970 ne rend pas d'instant : le processus seul
    // distingue encore deux serveurs vivants.
    let instant = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .map_or(0, |since| since.as_nanos());
    let mut name = target.as_os_str().to_os_string();
    name.push(format!(".{PARTIAL}-{}-{instant}", process::id()));
    PathBuf::from(name)
}

/// `from` copié dans `to`, qui ne doit pas exister, et écrit sur le disque
/// avant d'être renommé.
///
/// # Errors
///
/// Celle du système ; `AlreadyExists` si `to` est déjà là.
pub(super) fn copy_new(from: &Path, to: &Path) -> io::Result<u64> {
    let mut source = File::open(from)?;
    let mut copy = File::options().write(true).create_new(true).open(to)?;
    let bytes = io::copy(&mut source, &mut copy)?;
    // Renommé avant d'être sur le disque, un fichier pourrait apparaître
    // sous son nom, puis vide après une coupure de courant.
    copy.sync_all()?;
    Ok(bytes)
}
