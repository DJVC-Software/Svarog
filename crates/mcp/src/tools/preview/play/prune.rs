//! Les rendus de lecture d'avant (SV-375) : chaque montage différent en
//! laisse un dans le répertoire frère du projet, que rien ne relisait. Les
//! plus récents restent, pour qu'une annulation retrouve le sien sans
//! rendu ; les autres s'effacent.
//!
//! **Deux bornes** : un nombre de fichiers pour le son, d'un seul
//! tenant ; une taille pour les morceaux de l'image
//! (SV-449), dont un montage compte des dizaines et qu'un nombre
//! couperait au milieu d'un montage long. Les fichiers du montage lu
//! restent toujours, et comptent dans la borne.

use std::fs;
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// Ce qu'un répertoire de lecture garde : au plus tant de fichiers, et
/// au plus tant d'octets.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Budget {
    files: usize,
    bytes: u64,
}

/// Le son : l'état présent et les quelques annulations
/// qui le précèdent.
pub(super) const WHOLE: Budget = Budget {
    files: 4,
    bytes: u64::MAX,
};

/// Les morceaux de l'image : un gigaoctet, une heure de montage environ
/// au débit d'une lecture, quel que soit leur nombre.
pub(super) const PIECES: Budget = Budget {
    files: usize::MAX,
    bytes: 1 << 30,
};

/// Efface les rendus finis de `dir` au-delà de `budget`, les plus récents
/// gardés d'abord ; ceux de `kept`, le montage lu, restent toujours.
///
/// Au mieux : un fichier qui ne s'efface pas coûte de la place, jamais une
/// lecture, et la lecture n'a pas à échouer pour lui.
pub(super) fn prune(dir: &Path, kept: &[PathBuf], budget: Budget) {
    let Ok(entries) = fs::read_dir(dir) else {
        return;
    };
    let mut finished: Vec<(SystemTime, u64, PathBuf)> = entries
        .filter_map(Result::ok)
        .map(|entry| entry.path())
        .filter(|path| path.extension().is_some_and(|ext| ext == "mp4"))
        .filter_map(|path| {
            let metadata = fs::metadata(&path).ok()?;
            Some((metadata.modified().ok()?, metadata.len(), path))
        })
        .collect();
    finished.sort_by_key(|(modified, _, _)| std::cmp::Reverse(*modified));
    let (current, others): (Vec<_>, Vec<_>) = finished
        .into_iter()
        .partition(|(_, _, path)| kept.contains(path));
    let mut files = current.len();
    let mut bytes: u64 = current.iter().map(|(_, size, _)| size).sum();
    for (_, size, stale) in others {
        if files < budget.files && bytes.saturating_add(size) <= budget.bytes {
            files += 1;
            bytes = bytes.saturating_add(size);
        } else {
            let _ = fs::remove_file(stale);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::fs::{self, File};
    use std::time::{Duration, SystemTime};

    use super::{Budget, PIECES, WHOLE, prune};

    #[test]
    fn only_the_most_recent_renders_and_the_current_one_stay()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("svarog-prune-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        for age in 0..7_u64 {
            let file = File::create(dir.join(format!("{age}.mp4")))?;
            file.set_modified(start + Duration::from_secs(age))?;
        }
        File::create(dir.join("encours.part"))?;
        let current = dir.join("0.mp4");
        prune(&dir, &[current], WHOLE);
        let mut left: Vec<String> = fs::read_dir(&dir)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        fs::remove_dir_all(&dir)?;
        assert_eq!(left, ["0.mp4", "4.mp4", "5.mp4", "6.mp4", "encours.part"]);
        Ok(())
    }

    #[test]
    fn pieces_beyond_the_size_go_and_those_of_the_montage_stay()
    -> Result<(), Box<dyn std::error::Error>> {
        let dir = std::env::temp_dir().join(format!("svarog-prune-taille-{}", std::process::id()));
        fs::create_dir_all(&dir)?;
        let start = SystemTime::UNIX_EPOCH + Duration::from_secs(1_000_000);
        for age in 0..6_u64 {
            let file = File::create(dir.join(format!("{age}.mp4")))?;
            file.set_len(10)?;
            file.set_modified(start + Duration::from_secs(age))?;
        }
        // Trente octets : les deux du montage lu, les plus anciens, et le
        // plus récent des autres.
        let budget = Budget {
            files: PIECES.files,
            bytes: 30,
        };
        prune(&dir, &[dir.join("0.mp4"), dir.join("1.mp4")], budget);
        let mut left: Vec<String> = fs::read_dir(&dir)?
            .filter_map(Result::ok)
            .map(|entry| entry.file_name().to_string_lossy().into_owned())
            .collect();
        left.sort();
        fs::remove_dir_all(&dir)?;
        assert_eq!(left, ["0.mp4", "1.mp4", "5.mp4"]);
        Ok(())
    }
}
