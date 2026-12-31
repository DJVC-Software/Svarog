//! Les polices installées, lues dans le registre de Windows.
//!
//! `SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts` porte une valeur
//! par police : son nom d'affichage en nom de valeur, le fichier en
//! donnée. Sous `HKLM`, ce sont les polices de la machine et le fichier
//! est relatif à `%SystemRoot%\Fonts` ; sous `HKCU`, celles de la
//! session, relatives à son propre dossier de polices. Un nom de valeur
//! porte la nature de la police entre parenthèses et joint les faces
//! d'un même fichier par `&` :
//!
//! ```text
//! Arial (TrueType)                  REG_SZ    arial.ttf
//! Cambria & Cambria Math (TrueType) REG_SZ    cambria.ttc
//! Small Fonts (120)                 REG_SZ    SMALLF.FON
//! ```
//!
//! Le registre plutôt que `reg.exe` : la valeur revient en UTF-16, sans
//! passer par la page de code de la console, qui abîmerait un nom de
//! police non latin.
//!
//! Rien n'est remonté d'un registre qui ne se lit pas : l'index est vide,
//! et c'est le compilateur qui refuse le calque par un nom de police
//! introuvable.

use std::env;
use std::path::{Path, PathBuf};

use windows_registry::Key;

/// La clé des polices, sous `HKLM` comme sous `HKCU`.
const FONTS: &str = r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Fonts";

/// Ce que `drawtext` ouvre par freetype. Le registre déclare aussi des
/// `.fon` bitmap — « Small Fonts », « MS Sans Serif 8,10,12,14,18,24 » —
/// qu'il ne sait pas dessiner.
const READABLE: [&str; 3] = ["ttf", "ttc", "otf"];

/// Les polices de la machine, puis celles de la session.
pub(super) fn installed() -> Vec<(String, PathBuf)> {
    let mut found = declared(
        windows_registry::LOCAL_MACHINE,
        &fonts_dir("SystemRoot", "Fonts"),
    );
    let user = fonts_dir("LOCALAPPDATA", r"Microsoft\Windows\Fonts");
    found.extend(declared(windows_registry::CURRENT_USER, &user));
    found
}

/// Le dossier `suffix` sous la variable d'environnement `root` ; vide si
/// elle manque, auquel cas seuls les fichiers déclarés en absolu seront
/// retenus.
fn fonts_dir(root: &str, suffix: &str) -> PathBuf {
    env::var_os(root)
        .map_or_else(PathBuf::new, PathBuf::from)
        .join(suffix)
}

/// Les couples `(famille, fichier)` déclarés sous `root`, les fichiers
/// relatifs pris dans `dir`.
fn declared(root: &Key, dir: &Path) -> Vec<(String, PathBuf)> {
    let Ok(key) = root.open(FONTS) else {
        return Vec::new();
    };
    let Ok(values) = key.values() else {
        return Vec::new();
    };
    let mut found = Vec::new();
    for (name, value) in values {
        let Ok(file) = String::try_from(value) else {
            continue;
        };
        // Un fichier déclaré en absolu remplace `dir` ; c'est la forme
        // qu'une police installée pour la session porte.
        let path = dir.join(file);
        if !readable(&path) {
            continue;
        }
        found.extend(families(&name).map(|family| (family, path.clone())));
    }
    found
}

/// `path` est-il une police que freetype ouvre, et existe-t-il ? Le
/// registre garde des entrées dont le fichier est parti.
fn readable(path: &Path) -> bool {
    let known = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| READABLE.contains(&extension.to_lowercase().as_str()));
    known && path.is_file()
}

/// Les familles qu'un nom de valeur nomme : sans sa nature entre
/// parenthèses, et coupé sur `&` quand un fichier en porte plusieurs.
fn families(name: &str) -> impl Iterator<Item = String> {
    let bare = name
        .strip_suffix(')')
        .and_then(|head| head.rsplit_once(" ("))
        .map_or(name, |(head, _)| head);
    bare.split('&')
        .map(str::trim)
        .filter(|family| !family.is_empty())
        .map(str::to_owned)
        .collect::<Vec<_>>()
        .into_iter()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn named(name: &str) -> Vec<String> {
        families(name).collect()
    }

    #[test]
    fn a_value_name_gives_the_family_without_its_kind() {
        assert_eq!(named("Arial (TrueType)"), ["Arial"]);
        assert_eq!(named("Segoe UI Bold (TrueType)"), ["Segoe UI Bold"]);
        assert_eq!(named("Small Fonts (120)"), ["Small Fonts"]);
    }

    #[test]
    fn a_file_that_carries_several_faces_names_them_all() {
        assert_eq!(
            named("Cambria & Cambria Math (TrueType)"),
            ["Cambria", "Cambria Math"]
        );
    }

    #[test]
    fn a_name_without_a_kind_or_with_parentheses_of_its_own_is_kept() {
        assert_eq!(named("Courier 10,12,15"), ["Courier 10,12,15"]);
        assert_eq!(named("MS Sans Serif 8,10,12"), ["MS Sans Serif 8,10,12"]);
        assert_eq!(named(""), Vec::<String>::new());
    }

    #[test]
    fn the_machine_declares_fonts_that_freetype_opens() {
        let installed = installed();
        assert!(
            !installed.is_empty(),
            "un Windows sans une seule police TrueType n'existe pas"
        );
        for (family, path) in installed {
            assert!(!family.is_empty());
            assert!(path.is_file(), "{path:?}");
            let extension = path
                .extension()
                .and_then(|extension| extension.to_str())
                .unwrap_or_default()
                .to_lowercase();
            assert!(READABLE.contains(&extension.as_str()), "{path:?}");
        }
    }
}
