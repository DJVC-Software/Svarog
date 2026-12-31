//! Ce que devient au chargement un média qui n'est plus là où le fichier
//! le dit : retrouvé dans les répertoires candidats, ou rapporté manquant.
//!
//! Un projet voyage, ses médias aussi, et pas toujours ensemble. Les
//! chemins relatifs (`paths.rs`) suffisent tant qu'un projet est copié
//! avec eux ; pour le reste — un média déposé ailleurs, renommé, rangé
//! dans `media/` après coup —, le chargement les cherche avant de les
//! déclarer perdus. Il fouille, dans l'ordre : le répertoire du fichier de
//! projet, son `media/` (ADR 0005), puis ceux que l'appelant déclare. Sans
//! descendre dans les sous-répertoires : ce que l'appelant veut qu'on
//! fouille, il le déclare.
//!
//! Un média dont le fichier est là où l'index le dit n'est pas cherché,
//! ni relu : c'est sa présence qui compte, pas son contenu. Vérifier
//! l'empreinte de chaque média à chaque ouverture coûterait deux
//! mébioctets de lecture par média — un projet en compte des dizaines —
//! pour attraper le seul cas où un autre fichier a pris exactement son
//! chemin ; le rendu et l'aperçu liront ce qui est là.
//!
//! Deux passes pour les autres, et c'est le contenu qui tranche dans les
//! deux —
//! [`MediaIndex::relink`] recalcule l'empreinte du fichier trouvé et la
//! compare à celle de l'entrée : la taille, le BLAKE3 du premier et du
//! dernier mébioctet, et la durée sondée à l'import
//! ([`svarog_media::fingerprint`], dont l'angle mort est une modification
//! strictement au milieu, à taille et durée égales).
//!
//! 1. **Par nom** : le nom du fichier perdu, dans chaque répertoire
//!    candidat. C'est le cas courant — le projet a bougé, pas les médias —
//!    et il coûte un appel de métadonnées par répertoire.
//! 2. **Par empreinte** : tout fichier d'un répertoire candidat qui pèse
//!    exactement la taille attendue. La taille est le seul des quatre
//!    champs de l'empreinte qui se lise sans ouvrir le fichier : elle
//!    écarte le reste du répertoire pour un appel de métadonnées chacun,
//!    là où l'empreinte lirait deux mébioctets par fichier. C'est cette
//!    passe qui retrouve un média renommé.
//!
//! Ce qui reste introuvable est un [`MissingMedia`], dans
//! [`LoadReport::missing`](crate::LoadReport::missing) : l'index garde
//! alors le chemin où le média a été vu pour la dernière fois, et le
//! projet s'ouvre quand même — c'est l'appelant qui décide de relier, de
//! montrer ou de continuer sans.

use std::fs::{self, DirEntry};
use std::path::{Path, PathBuf};

use svarog_media::{MediaFingerprint, MediaIndex};
use svarog_timeline::MediaId;

/// Le répertoire de médias d'un projet, frère de son fichier (ADR 0005).
const MEDIA_DIR: &str = "media";

/// Un média que le chargement n'a retrouvé nulle part.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MissingMedia {
    /// Le média, tel que les clips de la timeline le nomment.
    pub id: MediaId,
    /// Où son fichier a été vu pour la dernière fois — à l'import ou au
    /// dernier relien —, résolu contre le répertoire du projet. L'index
    /// le garde : un média absent aujourd'hui est le même média, et le
    /// disque qui le porte peut revenir.
    pub last_path: PathBuf,
    /// Les répertoires fouillés pour lui, dans l'ordre : celui du projet,
    /// son `media/`, puis ceux que l'appelant a déclarés. Y déposer le
    /// fichier suffit à ce que le prochain chargement le retrouve.
    pub candidates: Vec<PathBuf>,
}

/// Retrouve dans les répertoires candidats les médias dont le fichier
/// n'est pas là où l'index le dit, et rend ceux qui restent introuvables.
/// Un média retrouvé prend son nouveau chemin.
pub(super) fn search(
    index: &mut MediaIndex,
    project_dir: &Path,
    declared: &[PathBuf],
) -> Vec<MissingMedia> {
    let dirs = candidates(project_dir, declared);
    let mut missing = Vec::new();
    for (id, last_path, print) in absent(index) {
        let found = relink(index, id, by_name(&dirs, &last_path))
            .or_else(|| relink(index, id, by_size(&dirs, print.size)));
        if found.is_none() {
            missing.push(MissingMedia {
                id,
                last_path,
                candidates: dirs.clone(),
            });
        }
    }
    missing
}

/// Les médias dont le fichier n'est pas là où l'index le dit, avec leur
/// dernier chemin et leur empreinte. Lus d'un bloc avant toute recherche :
/// c'est l'index que la recherche écrit.
fn absent(index: &MediaIndex) -> Vec<(MediaId, PathBuf, MediaFingerprint)> {
    index
        .iter()
        // Une suite d'images est là quand sa première image l'est : son
        // motif n'est le nom d'aucun fichier (SV-433).
        .filter(|(_, entry)| !entry.is_on_disk())
        .map(|(id, entry)| (id, entry.path.clone(), entry.fingerprint))
        .collect()
}

/// Les répertoires fouillés, dans l'ordre, sans redite : un répertoire
/// déclaré qui est déjà celui du projet ne se fouille pas deux fois. La
/// comparaison est textuelle — deux écritures d'un même répertoire sont
/// deux répertoires, au prix d'une fouille de plus.
fn candidates(project_dir: &Path, declared: &[PathBuf]) -> Vec<PathBuf> {
    let mut dirs = vec![project_dir.to_path_buf(), project_dir.join(MEDIA_DIR)];
    for dir in declared {
        if !dirs.contains(dir) {
            dirs.push(dir.clone());
        }
    }
    dirs
}

/// Le premier candidat qui a le contenu du média `id`, désormais son
/// chemin ; `None` si aucun ne l'a. C'est [`MediaIndex::relink`] qui juge,
/// et son refus est ici une réponse, pas une erreur : un fichier qui porte
/// le nom d'un autre, ou qui pèse son poids, n'est pas ce média.
fn relink(index: &mut MediaIndex, id: MediaId, candidates: Vec<PathBuf>) -> Option<PathBuf> {
    candidates
        .into_iter()
        .find(|path| index.relink(id, path).is_ok())
}

/// Le nom du fichier perdu dans chaque répertoire candidat, dans l'ordre.
fn by_name(dirs: &[PathBuf], last_path: &Path) -> Vec<PathBuf> {
    let Some(name) = last_path.file_name() else {
        return Vec::new();
    };
    dirs.iter()
        .map(|dir| dir.join(name))
        .filter(|path| path.is_file())
        .collect()
}

/// Les fichiers des répertoires candidats qui pèsent exactement `size`,
/// par répertoire puis par nom — `read_dir` ne promet aucun ordre, et deux
/// chargements du même disque doivent faire le même choix.
fn by_size(dirs: &[PathBuf], size: u64) -> Vec<PathBuf> {
    let mut found = Vec::new();
    for dir in dirs {
        // Un répertoire candidat qui ne s'ouvre pas — déclaré mais absent,
        // ou sans droit de lecture — n'est pas une erreur du chargement :
        // le média sera rapporté manquant avec la liste de ce qui a été
        // fouillé. Une entrée qui ne se lit pas est écartée de même.
        let Ok(entries) = fs::read_dir(dir) else {
            continue;
        };
        let mut here: Vec<PathBuf> = entries
            .flatten()
            .filter(|entry| weighs(entry, size))
            .map(|entry| entry.path())
            .collect();
        here.sort();
        found.append(&mut here);
    }
    found
}

/// Vrai si l'entrée est un fichier de `size` octets.
fn weighs(entry: &DirEntry, size: u64) -> bool {
    entry
        .metadata()
        .is_ok_and(|data| data.is_file() && data.len() == size)
}
