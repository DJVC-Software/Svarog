//! Un fichier de la lecture (SV-366) : son nom fini, et le provisoire que
//! le rendu écrit avant de le renommer.

use std::path::{Path, PathBuf};

use super::prune::Budget;

/// Un fichier de la lecture : fini, et provisoire tant qu'il se rend.
pub(super) struct Piece {
    /// Le fichier fini.
    pub(super) file: PathBuf,
    /// Le fichier que le rendu écrit, renommé à sa fin.
    pub(super) part: PathBuf,
    /// Ce que son répertoire garde des rendus d'avant.
    pub(super) budget: Budget,
}

impl Piece {
    /// `<dir>/<key>.mp4`, et son provisoire, sous `budget`.
    pub(super) fn named(dir: &Path, key: &str, budget: Budget) -> Self {
        Self {
            file: dir.join(format!("{key}.mp4")),
            part: dir.join(format!("{key}.part")),
            budget,
        }
    }
}
