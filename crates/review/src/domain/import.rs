//! Les fichiers déposés sur la fenêtre de montage (SV-350) : chacun est
//! importé par `media_import`, un appel par fichier, dans l'ordre du dépôt
//! ([`Review::import`](super::Review::import)).
//!
//! **Un import est une écriture comme un geste** : il change le projet, sa
//! liste des médias, et la scène relue dans la même session le montre. Il
//! en tient le vol ([`Desk::writing`](super::Desk::writing)), qu'une
//! fermeture de la fenêtre attend, et sa réponse en a la forme, ce qu'il
//! laisse à dire compris : chaque fichier qui n'est pas entré, sous son nom
//! ([`Said::Unimported`](super::Said::Unimported)).
//!
//! **Le chemin se juge ici, à la frontière** (docs/INGENIERIE.md § 7) :
//! absolu, parce que le serveur ne juge qu'une forme absolue et refuse
//! l'autre par `path_outside_roots`, un refus qui ne dirait pas la vraie
//! faute ; en UTF-8, parce qu'il voyage dans une chaîne JSON, où un chemin
//! qui ne s'y écrit pas serait remplacé en route par un autre (`path.rs`).
//! Un chemin qui ne part pas se dit sous le nom de son fichier, comme un
//! refus du serveur. Rien d'autre ne se juge ici : que le fichier existe,
//! qu'il soit un média ou qu'il tombe sous une racine, le serveur le dit,
//! et son refus se montre tel qu'il l'écrit.
//!
//! **Un fichier se nomme par son nom**, jamais par son chemin : c'est ce
//! que la liste des médias montre de lui, `media_list` ne rendant que le
//! nom, et le chemin d'un fichier hors des racines n'a pas à s'écrire à
//! l'écran.

use std::path::Path;

use super::desk::Flight;
use super::{Call, Phase, Review, Said};

/// Le constat d'un chemin relatif, que le serveur ne jugerait pas.
const RELATIVE: &str = "chemin relatif";

/// Le constat d'un chemin qu'une chaîne JSON ne porte pas.
const NOT_UTF8: &str = "chemin hors UTF-8";

/// Un fichier déposé sur la fenêtre : son nom, et son chemin dans la forme
/// que `media_import` lit, ou le constat qui le retient.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Dropped {
    /// Le nom du fichier, que la fenêtre montre ; le chemin entier s'il
    /// n'en a pas.
    pub name: String,
    /// Le chemin, absolu et en UTF-8 ; sinon le constat de la fenêtre.
    pub path: Result<String, &'static str>,
}

impl Dropped {
    /// Le fichier `path`, tel qu'egui le rend d'un dépôt.
    #[must_use]
    pub fn new(path: &Path) -> Self {
        let name = path.file_name().map_or_else(
            || path.display().to_string(),
            |name| name.to_string_lossy().into_owned(),
        );
        let path = if path.is_absolute() {
            path.to_str().map(str::to_owned).ok_or(NOT_UTF8)
        } else {
            Err(RELATIVE)
        };
        Self { name, path }
    }
}

/// Un fichier d'un dépôt qui n'est pas entré au projet : son nom, et ce qui
/// l'en a empêché, le refus du serveur tel qu'il l'écrit ou le constat de
/// la fenêtre.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Unimported {
    /// Le nom du fichier.
    pub name: String,
    /// Ce qui l'a empêché d'entrer.
    pub said: Said,
}

impl Review {
    /// Fait importer les fichiers déposés `files` : rend l'import à
    /// envoyer, que la fenêtre tient désormais pour une écriture en vol.
    ///
    /// `None` sans scène montrée, ou tant qu'un appel attend sa réponse ;
    /// la fenêtre garde alors les fichiers, et les redonne à l'image
    /// suivante.
    #[must_use]
    pub fn import(&mut self, files: &[Dropped]) -> Option<Call> {
        let Phase::Attached(desk) = &mut self.phase else {
            return None;
        };
        let call = desk
            .start(Flight::Writing)
            .then(|| Call::Import(files.to_vec()));
        self.follow.sent(call)
    }
}

#[cfg(test)]
mod tests {
    use std::env;
    use std::path::PathBuf;

    use super::*;

    /// La mutation qu'il tue : le nom pris du chemin entier, que l'écran
    /// montrerait au lieu de celui du fichier.
    #[test]
    fn a_dropped_file_leaves_by_its_absolute_path_under_its_name() {
        let path = env::temp_dir().join("Plan large.mp4");
        let dropped = Dropped::new(&path);
        assert_eq!(dropped.name, "Plan large.mp4");
        assert_eq!(dropped.path.as_deref().ok(), path.to_str());
    }

    /// La mutation qu'il tue : la forme relative admise, que le serveur
    /// refuserait en nommant ses racines et non la faute.
    #[test]
    fn a_relative_path_does_not_leave() {
        let dropped = Dropped::new(Path::new("plan.mp4"));
        assert_eq!(dropped.name, "plan.mp4");
        assert_eq!(dropped.path, Err("chemin relatif"));
    }

    /// Un nom de fichier que JSON ne peut pas porter : une moitié de paire
    /// UTF-16 isolée sous Windows, un octet hors UTF-8 ailleurs.
    #[cfg(windows)]
    fn not_utf8() -> PathBuf {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;
        env::temp_dir().join(OsString::from_wide(&[0xD800, u16::from(b'x')]))
    }

    #[cfg(unix)]
    fn not_utf8() -> PathBuf {
        use std::ffi::OsStr;
        use std::os::unix::ffi::OsStrExt;
        env::temp_dir().join(OsStr::from_bytes(b"\xffx"))
    }

    /// La mutation qu'il tue : le chemin écrit avec perte, `to_string_lossy`,
    /// qui nommerait au serveur un autre fichier.
    #[test]
    fn a_path_json_cannot_carry_does_not_leave() {
        assert_eq!(Dropped::new(&not_utf8()).path, Err("chemin hors UTF-8"));
    }
}
