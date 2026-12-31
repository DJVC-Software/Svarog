//! La forme écrite des chemins de médias : relative au fichier de projet
//! quand elle peut l'être, résolue contre son répertoire à la relecture.
//!
//! Un projet copié ailleurs avec ses médias les retrouve sans rien relier,
//! à une condition : que le fichier dise où ils sont *par rapport à lui*,
//! jamais par rapport au disque de celui qui l'a écrit. L'ADR 0005,
//! « Les chemins », fixe donc la forme écrite — relative au répertoire du
//! fichier quand un chemin relatif y mène, absolue sinon, `/` pour
//! séparateur quel que soit l'OS qui écrit — et laisse l'index garder en
//! mémoire la forme de l'OS. La conversion est ici, aux deux bouts de
//! `io` : [`to_json_in`] à l'écriture, [`resolved`] à la relecture.
//!
//! Le répertoire frère `<nom>.svarog.d/` (ADR 0005) se nomme ici aussi,
//! et c'est tout autre chose : ce chemin-là n'est **pas** écrit dans le
//! fichier, il se **dérive** de celui du projet et de l'étiquette de
//! langue (`sibling.rs`, `subtitles.rs`). Un `.svarog` ne nomme donc
//! aucun chemin de sous-titres, et le chargement n'a rien de plus à juger
//! contre les racines de l'appelant.
//!
//! Deux chemins n'ont pas toujours de chemin relatif de l'un à l'autre :
//! sous Windows, `C:\` et `D:\` n'ont aucune racine commune, pas plus que
//! deux serveurs UNC, et aucun nombre de `..` ne les traverse. Le chemin
//! s'écrit alors absolu — un projet déplacé sur un autre lecteur devra
//! relier ces médias-là (`relink.rs`), là où ceux qui l'accompagnent
//! suivent. Un `..` déjà présent dans l'un des deux chemins fait de même :
//! ce qu'il traverse dépend de ce qu'il y a sur le disque — un lien
//! symbolique n'y remonte pas d'un cran —, donc on ne le compte pas.
//! Sauf dans un cas, qui est celui de la relecture (SV-499) : un chemin
//! qui commence par le répertoire du projet tout entier s'écrit par ce
//! qui le suit, `..` compris, sans rien compter — c'est mot pour mot ce
//! que [`resolved`] a posé derrière ce répertoire. Un `../proxies/p.mp4`
//! relu puis réécrit reste donc `../proxies/p.mp4`, et non le chemin
//! absolu qui rendait le projet indéplaçable.

use std::collections::BTreeMap;
use std::path::{Component, Path, PathBuf};

use serde::Serialize;
use svarog_media::MediaIndex;
use svarog_speech::{Glossary, LanguageTag};
use svarog_timeline::Timeline;

use crate::domain::{CURRENT_SCHEMA, ProjectMeta, ProjectParts, ProjectSettings};
use crate::error::Error;
use crate::format;
use crate::subtitles::SubtitleTrack;

/// Le projet en JSON canonique, tel qu'un fichier posé dans `project_dir`
/// le porte : ses chemins de médias relatifs à ce répertoire quand ils
/// peuvent l'être, absolus sinon, `/` pour séparateur.
///
/// # Errors
///
/// [`Error::Json`] si une valeur ne s'écrit pas en JSON — le chemin d'un
/// média qui n'est pas de l'UTF-8 est le seul cas, et il se refuse déjà
/// sans ce ticket.
pub(super) fn to_json_in(parts: ProjectParts<'_>, project_dir: &Path) -> Result<String, Error> {
    // L'index est copié pour être réécrit : la forme écrite est celle du
    // fichier, l'index que l'appelant tient garde la sienne.
    let mut media = parts.media.clone();
    media.rewrite_paths(|path| written(path, project_dir));
    format::write(&Written {
        // Un projet en mémoire est au schéma courant, qu'il ait été
        // construit ici ou migré à la lecture — c'est ce que
        // `Project::schema_version` rend —, et des pièces empruntées n'en
        // portent pas d'autre.
        schema_version: CURRENT_SCHEMA,
        metadata: parts.metadata,
        timeline: parts.timeline,
        media,
        glossary: parts.glossary,
        subtitles: parts.subtitles,
        settings: parts.settings,
    })
}

/// Le projet tel qu'il s'écrit : ses champs empruntés, l'index des médias
/// remplacé par celui dont les chemins sont à la forme du fichier. Miroir
/// de [`Project`](crate::Project) comme `Stored` l'est à la relecture —
/// mêmes noms, aucun de plus —, et un champ ajouté au projet s'ajoute ici,
/// ce que l'aller-retour de `tests/io.rs` rappelle.
#[derive(Serialize)]
struct Written<'a> {
    schema_version: u32,
    metadata: &'a ProjectMeta,
    timeline: &'a Timeline,
    media: MediaIndex,
    glossary: Option<&'a Glossary>,
    subtitles: &'a BTreeMap<LanguageTag, SubtitleTrack>,
    settings: &'a ProjectSettings,
}

/// Le chemin `path` tel que le fichier de `project_dir` l'écrit.
///
/// Un chemin qui n'est pas de l'UTF-8 est rendu tel quel : le remplacer
/// par U+FFFD désignerait un autre fichier, et l'écriture du JSON le
/// refusera. Un chemin déjà relatif l'est au répertoire courant du
/// processus qui a importé le média, et l'index ne dit pas lequel : il
/// s'écrit tel quel, à ses séparateurs près.
pub(super) fn written(path: &Path, project_dir: &Path) -> PathBuf {
    let relative = relative_to(path, project_dir);
    let chosen = relative.as_deref().unwrap_or(path);
    with_forward_slashes(chosen).map_or_else(|| chosen.to_path_buf(), PathBuf::from)
}

/// Le chemin `path` tel que le fichier de `project_dir` le porte, ramené à
/// la forme de l'OS : sous `project_dir` s'il est relatif, reconstruit
/// composant par composant sinon — un fichier écrit sous Windows porte des
/// `/` que l'index n'a pas à garder.
pub(super) fn resolved(path: &Path, project_dir: &Path) -> PathBuf {
    // `has_root` et non `is_absolute` : sous Windows, un chemin absolu
    // d'Unix n'a pas de préfixe de lecteur, et le poser sous le répertoire
    // du projet lui donnerait un sens qu'il n'a pas.
    let mut resolved = if path.has_root() {
        PathBuf::new()
    } else {
        project_dir.to_path_buf()
    };
    resolved.extend(path.components());
    resolved
}

/// Le chemin relatif qui mène de `base` à `path`, tous deux absolus ;
/// `None` quand il n'y en a pas — deux racines différentes, un chemin
/// relatif, un `..` dans `base`, ou un `..` dans `path` ailleurs que
/// derrière `base` entier (voir la doc du module).
fn relative_to(path: &Path, base: &Path) -> Option<PathBuf> {
    if !path.is_absolute() || !base.is_absolute() || climbs(base) {
        return None;
    }
    let mut wanted = path.components().peekable();
    let mut from = base.components().peekable();
    let mut shared = false;
    while wanted.peek().is_some() && wanted.peek() == from.peek() {
        wanted.next();
        from.next();
        shared = true;
    }
    // Rien en commun, pas même la racine : deux lecteurs, ou deux serveurs.
    if !shared {
        return None;
    }
    let rest: PathBuf = wanted.collect();
    let mut relative = PathBuf::new();
    for _ in from {
        relative.push(Component::ParentDir);
    }
    // Sous `base` entier, `base` suivi de `rest` est `path` mot pour mot :
    // ses `..` se gardent sans rien supposer du disque. Au-dessus, compter
    // les siens avec ceux qui sortent de `base` en supposerait.
    if !relative.as_os_str().is_empty() && climbs(&rest) {
        return None;
    }
    relative.push(rest);
    Some(relative)
}

/// Vrai si le chemin remonte d'un cran quelque part.
fn climbs(path: &Path) -> bool {
    path.components().any(|part| part == Component::ParentDir)
}

/// Le chemin écrit avec `/` pour séparateur ; `None` si un de ses
/// composants n'est pas de l'UTF-8.
fn with_forward_slashes(path: &Path) -> Option<String> {
    let mut text = String::new();
    for component in path.components() {
        match component {
            // Le préfixe Windows porte ses propres séparateurs, et un nom
            // de partage ou de serveur n'en contient pas : `\\s\p` devient
            // `//s/p`, `C:` reste `C:`.
            Component::Prefix(prefix) => {
                text.push_str(&prefix.as_os_str().to_str()?.replace('\\', "/"));
            }
            Component::RootDir => text.push('/'),
            other => {
                if !text.is_empty() && !text.ends_with('/') {
                    text.push('/');
                }
                text.push_str(other.as_os_str().to_str()?);
            }
        }
    }
    Some(text)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un chemin absolu de cet OS, composant par composant.
    fn absolute(parts: &[&str]) -> PathBuf {
        let root = if cfg!(windows) { r"C:\" } else { "/" };
        parts
            .iter()
            .fold(PathBuf::from(root), |path, part| path.join(part))
    }

    #[test]
    fn a_media_under_the_project_dir_is_written_relative_with_forward_slashes() {
        let written = written(&absolute(&["p", "media", "clip.mp4"]), &absolute(&["p"]));
        assert_eq!(written, PathBuf::from("media/clip.mp4"));
    }

    #[test]
    fn a_media_beside_the_project_dir_is_written_by_climbing_up() {
        let written = written(
            &absolute(&["sources", "clip.mp4"]),
            &absolute(&["p", "sous"]),
        );
        assert_eq!(written, PathBuf::from("../../sources/clip.mp4"));
    }

    #[test]
    fn a_relative_media_path_keeps_its_own_form() {
        let written = written(Path::new("media/clip.mp4"), &absolute(&["p"]));
        assert_eq!(written, PathBuf::from("media/clip.mp4"));
    }

    #[test]
    fn a_path_that_climbs_outside_the_project_dir_stays_absolute() {
        let written = written(&absolute(&["p", "..", "clip.mp4"]), &absolute(&["q"]));
        let expected = if cfg!(windows) {
            "C:/p/../clip.mp4"
        } else {
            "/p/../clip.mp4"
        };
        assert_eq!(
            written,
            PathBuf::from(expected),
            "ce qu'un `..` traverse dépend du disque"
        );
    }

    #[cfg(windows)]
    #[test]
    fn two_drives_have_no_relative_path_so_the_absolute_one_is_written() {
        let project_dir = Path::new(r"C:\p");
        assert_eq!(
            relative_to(Path::new(r"D:\sources\clip.mp4"), project_dir),
            None,
            "aucun `..` ne mène d'un lecteur à l'autre"
        );
        assert_eq!(
            written(Path::new(r"D:\sources\clip.mp4"), project_dir),
            PathBuf::from("D:/sources/clip.mp4")
        );
        assert_eq!(
            written(Path::new(r"\\serveur\partage\clip.mp4"), project_dir),
            PathBuf::from("//serveur/partage/clip.mp4")
        );
    }

    #[test]
    fn a_written_path_that_climbs_is_written_again_as_it_was() {
        let project_dir = absolute(&["p", "projets"]);
        for form in [
            "../proxies/proxy.mp4",
            "media/../clip.mp4",
            "media/clip.mp4",
        ] {
            let read = resolved(Path::new(form), &project_dir);
            assert_eq!(written(&read, &project_dir), PathBuf::from(form));
        }
    }

    #[test]
    fn a_written_path_comes_back_to_the_os_form_under_the_project_dir() {
        let project_dir = absolute(&["ailleurs"]);
        assert_eq!(
            resolved(Path::new("media/clip.mp4"), &project_dir),
            project_dir.join("media").join("clip.mp4")
        );
        let written = if cfg!(windows) {
            "C:/x/clip.mp4"
        } else {
            "/x/clip.mp4"
        };
        assert_eq!(
            resolved(Path::new(written), &project_dir),
            absolute(&["x", "clip.mp4"]),
            "un chemin absolu ne passe pas sous le répertoire du projet"
        );
    }
}
