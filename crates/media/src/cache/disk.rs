//! Ce qui touche le disque, et comment rien n'y reste à moitié écrit : un
//! fichier — entrée ou index — s'écrit sous un nom provisoire (`.tmp`
//! avant l'extension, `key.rs`), puis est renommé sur son nom final. Le
//! renommage est atomique sur les systèmes de fichiers visés : le nom
//! final désigne l'ancien contenu ou le nouveau, jamais un mélange, et un
//! moteur qui tombe pendant l'écriture laisse un provisoire que personne ne
//! prend pour une entrée, et que l'ouverture suivante balaie (`sweep.rs`).
//!
//! La synchronisation avant le renommage ([`Durability::Synced`]) est ce
//! qui rend la promesse vraie après une coupure de courant : sans elle, le
//! nom peut atteindre le disque avant les octets. Une entrée la paie
//! toujours — ce que le producteur a laissé en attente, qu'il faudrait
//! écrire de toute façon —, l'index aussi quand il change de contenu. Mais
//! l'index se réécrit à chaque accès à une entrée présente, pour son ordre
//! d'accès seulement, et ce chemin est celui de `preview_frame` cache
//! chaud (docs/INGENIERIE.md § 4.2) : là, il s'écrit sans synchronisation
//! ([`Durability::Unsynced`]). Ce qu'une coupure peut coûter alors, c'est
//! un accès non retenu — une éviction un peu moins bonne — ou, au pire, un
//! index qui ne se lit plus, et le cache repart vide ([`load_index`]) ;
//! jamais une entrée partielle prise pour entière.
//!
//! Un `cache.json` qui ne se lit pas, ou d'une autre version que
//! [`Index::VERSION`], n'est pas une erreur : ce serait bloquer tout ce
//! qui porte le cache pour des fichiers qu'on peut reproduire. Il est dit,
//! et le cache repart vide (`cache.rs`).

use std::fs::{self, File};
use std::io::{self, Write};
use std::path::Path;

use serde::Deserialize;

use crate::domain::Error;

use super::index::Index;
use super::key::TEMP_MARK;

/// Ce que l'écriture d'un index attend du disque avant de le renommer.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Durability {
    /// `sync_all` d'abord : après une coupure, l'index est l'ancien ou le
    /// nouveau.
    Synced,
    /// Écriture et renommage seulement : après une coupure, l'index peut
    /// être l'ancien, le nouveau, ou ne pas se lire.
    Unsynced,
}

/// L'index en `path` : vide si le fichier n'existe pas encore ; `None`
/// s'il existe mais ne se lit pas comme un index de la version
/// [`Index::VERSION`] — le refus et sa cause sont journalisés ici, et
/// c'est à l'appelant de repartir vide.
pub(super) fn load_index(path: &Path) -> Option<Index> {
    let bytes = match fs::read(path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == io::ErrorKind::NotFound => return Some(Index::default()),
        Err(error) => return rejected(path, &error),
    };
    match parse_index(&bytes) {
        Ok(index) => Some(index),
        Err(error) => rejected(path, &error),
    }
}

/// `bytes` comme un index de la version que ce code lit. La version se lit
/// d'abord, seule : un fichier d'une autre version se dit par son numéro,
/// pas par le premier de ses champs qu'on ne connaît pas.
fn parse_index(bytes: &[u8]) -> io::Result<Index> {
    #[derive(Deserialize)]
    struct Header {
        version: u32,
    }
    let header: Header = serde_json::from_slice(bytes).map_err(invalid)?;
    if header.version != Index::VERSION {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            format!(
                "index en version {}, ce code lit la version {}",
                header.version,
                Index::VERSION
            ),
        ));
    }
    serde_json::from_slice(bytes).map_err(invalid)
}

fn rejected(path: &Path, error: &io::Error) -> Option<Index> {
    tracing::warn!(path = %path.display(), %error, "index illisible, le cache repart vide");
    None
}

/// Écrit `index` en `path`, par `cache.tmp.json` puis renommage.
///
/// # Errors
///
/// [`Error::Unwritable`] si le provisoire ne s'écrit pas ou ne se renomme
/// pas ; `path` garde alors son ancien contenu.
pub(super) fn save_index(index: &Index, path: &Path, durability: Durability) -> Result<(), Error> {
    let temp = path.with_extension(format!("{TEMP_MARK}.json"));
    let bytes = serde_json::to_vec(index).map_err(|source| unwritable(&temp, invalid(source)))?;
    let written = File::create(&temp)
        .and_then(|mut file| {
            file.write_all(&bytes)?;
            match durability {
                Durability::Synced => file.sync_all(),
                Durability::Unsynced => Ok(()),
            }
        })
        .and_then(|()| fs::rename(&temp, path));
    if let Err(source) = written {
        discard(&temp);
        return Err(unwritable(path, source));
    }
    Ok(())
}

/// Fait de `temp`, que le producteur vient d'écrire, le fichier `target`,
/// et rend sa taille.
///
/// # Errors
///
/// [`Error::Unwritable`] sur `temp` si le producteur n'a rien écrit ou si
/// le fichier ne se synchronise pas, sur `target` s'il ne se renomme pas ;
/// `temp` est effacé dans les deux cas.
pub(super) fn commit(temp: &Path, target: &Path) -> Result<u64, Error> {
    let committed = sync_and_measure(temp).and_then(|bytes| {
        fs::rename(temp, target).map_err(|source| unwritable(target, source))?;
        Ok(bytes)
    });
    if committed.is_err() {
        discard(temp);
    }
    committed
}

/// La taille de `temp`, une fois ses octets sur le disque.
///
/// Ouvert en écriture sans rien écrire : Windows refuse de synchroniser
/// (`FlushFileBuffers`) un fichier ouvert en lecture seule.
fn sync_and_measure(temp: &Path) -> Result<u64, Error> {
    let file = fs::OpenOptions::new()
        .write(true)
        .open(temp)
        .map_err(|source| {
            if source.kind() == io::ErrorKind::NotFound {
                unwritable(temp, io::Error::new(source.kind(), "aucun fichier produit"))
            } else {
                unwritable(temp, source)
            }
        })?;
    file.sync_all()
        .and_then(|()| file.metadata())
        .map(|metadata| metadata.len())
        .map_err(|source| unwritable(temp, source))
}

/// Efface `path` s'il existe. L'échec qui remonte est celui de
/// l'opération en cours ; un fichier qui résiste à l'effacement se
/// signale, il ne le remplace pas.
pub(super) fn discard(path: &Path) {
    match fs::remove_file(path) {
        Ok(()) => {}
        Err(error) if error.kind() == io::ErrorKind::NotFound => {}
        Err(error) => {
            tracing::warn!(path = %path.display(), %error, "fichier non effacé");
        }
    }
}

pub(super) fn unwritable(path: &Path, source: io::Error) -> Error {
    Error::Unwritable {
        path: path.to_path_buf(),
        source,
    }
}

fn invalid(source: serde_json::Error) -> io::Error {
    io::Error::new(io::ErrorKind::InvalidData, source)
}

#[cfg(test)]
mod tests {
    use std::error::Error as StdError;
    use std::path::PathBuf;

    use super::*;

    type TestResult = Result<(), Box<dyn StdError>>;

    // Un dossier par test, dans le dossier temporaire du système : deux
    // tests ne se marchent pas dessus.
    fn temp_dir(name: &str) -> io::Result<PathBuf> {
        let dir = std::env::temp_dir().join(format!(
            "svarog-media-cache-disk-{}-{name}",
            std::process::id()
        ));
        fs::create_dir_all(&dir)?;
        Ok(dir)
    }

    #[test]
    fn a_missing_index_is_empty_and_a_saved_one_is_read_back_without_temporary() -> TestResult {
        let dir = temp_dir("index")?;
        let path = dir.join("cache.json");
        assert_eq!(load_index(&path), Some(Index::default()));
        let mut index = Index::default();
        index.insert("a/b.mp4".to_owned(), 7);
        for durability in [Durability::Synced, Durability::Unsynced] {
            save_index(&index, &path, durability)?;
            assert_eq!(load_index(&path), Some(index.clone()), "{durability:?}");
            assert!(
                !dir.join("cache.tmp.json").exists(),
                "le provisoire est renommé ({durability:?})"
            );
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn an_index_that_is_not_json_or_of_another_version_is_none() -> TestResult {
        let dir = temp_dir("corrupt")?;
        let path = dir.join("cache.json");
        for content in [
            r#"{"clock":"#,
            r#"{"version":2,"clock":0,"entries":{}}"#,
            r#"{"clock":0,"entries":{}}"#,
        ] {
            fs::write(&path, content)?;
            assert_eq!(load_index(&path), None, "{content}");
        }
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_commit_renames_the_temporary_and_reports_its_size() -> TestResult {
        let dir = temp_dir("commit")?;
        let (temp, target) = (dir.join("x.tmp.bin"), dir.join("x.bin"));
        fs::write(&temp, [0; 1234])?;
        assert_eq!(commit(&temp, &target)?, 1234);
        assert!(!temp.exists());
        assert_eq!(fs::metadata(&target)?.len(), 1234);
        fs::remove_dir_all(dir)?;
        Ok(())
    }

    #[test]
    fn a_commit_without_a_produced_file_is_unwritable_on_the_temporary() -> TestResult {
        let dir = temp_dir("nothing")?;
        let (temp, target) = (dir.join("x.tmp.bin"), dir.join("x.bin"));
        let refused = commit(&temp, &target);
        assert!(
            matches!(&refused, Err(Error::Unwritable { path, source })
                if *path == temp && source.to_string() == "aucun fichier produit"),
            "{refused:?}"
        );
        assert!(!target.exists());
        fs::remove_dir_all(dir)?;
        Ok(())
    }
}
