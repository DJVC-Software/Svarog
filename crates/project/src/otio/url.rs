//! L'URL `file://` d'un média : son chemin absolu, en `/`, encodé.
//!
//! RFC 8089 : `file:///home/u/clip.mp4`, `file:///C:/Users/u/clip.mp4`,
//! `file://serveur/partage/clip.mp4` pour un chemin UNC. Le chemin se lit
//! composant par composant, tel que l'OS le découpe : c'est lui qui sait
//! qu'un `\` sépare sous Windows et qu'un `C:` est un lecteur. Chaque
//! segment — et l'hôte d'un chemin UNC — est encodé en pour-cent sur ses
//! octets UTF-8, hors les caractères non réservés `A-Za-z0-9-._~`
//! (RFC 3986 § 2.3) : l'espace,
//! `é`, `#`, `?` et `%` passent sans ambiguïté, et `urllib`, par quoi les
//! adaptateurs OTIO en Python relisent l'URL, les rend tels quels. Un
//! chemin relatif se résout d'abord contre le répertoire du fichier projet
//! (ADR 0005, « Les chemins ») ; ce qui reste relatif après cela n'a pas
//! d'URL, pas plus qu'un chemin qui n'est pas de l'UTF-8 valide : le
//! remplacer par U+FFFD désignerait un autre fichier.

use std::ffi::OsStr;
use std::path::{Component, Path, PathBuf, Prefix};

/// Le chemin absolu de `path` : lui-même s'il l'est, sinon sous
/// `project_dir` ; `None` si le résultat ne l'est toujours pas.
pub(super) fn absolute(path: &Path, project_dir: &Path) -> Option<PathBuf> {
    let resolved = if path.is_absolute() {
        path.to_path_buf()
    } else {
        project_dir.join(path)
    };
    resolved.is_absolute().then_some(resolved)
}

/// L'URL `file://` d'un chemin absolu ; `None` si le chemin n'est pas de
/// l'UTF-8 valide — une URL s'écrit sur des octets UTF-8, et remplacer ce
/// qui n'en est pas par U+FFFD désignerait un autre fichier, sans le dire.
pub(super) fn file_url(path: &Path) -> Option<String> {
    path.to_str()?;
    let mut url = String::from("file://");
    for component in path.components() {
        match component {
            Component::Prefix(prefix) => push_prefix(&mut url, prefix.kind()),
            // La racine est le `/` que le premier segment apporte.
            Component::RootDir => {}
            Component::CurDir => push_segment(&mut url, OsStr::new(".")),
            Component::ParentDir => push_segment(&mut url, OsStr::new("..")),
            Component::Normal(segment) => push_segment(&mut url, segment),
        }
    }
    Some(url)
}

/// Le préfixe Windows : `/C:` pour un lecteur, `serveur/partage` pour un
/// chemin réseau, dont le serveur tient lieu d'hôte de l'URL.
fn push_prefix(url: &mut String, prefix: Prefix<'_>) {
    match prefix {
        Prefix::Disk(letter) | Prefix::VerbatimDisk(letter) => {
            url.push('/');
            url.push(char::from(letter));
            url.push(':');
        }
        Prefix::UNC(server, share) | Prefix::VerbatimUNC(server, share) => {
            // L'hôte s'encode comme un segment : un nom de serveur porte ce
            // que l'annuaire du réseau lui donne, accents compris.
            push_encoded(url, server);
            push_segment(url, share);
        }
        Prefix::Verbatim(name) | Prefix::DeviceNS(name) => push_segment(url, name),
    }
}

/// Les chiffres du pour-cent, en majuscules (RFC 3986 § 2.1).
const HEX: &[u8; 16] = b"0123456789ABCDEF";

/// `/` puis le segment, encodé octet par octet hors les non réservés.
fn push_segment(url: &mut String, segment: &OsStr) {
    url.push('/');
    push_encoded(url, segment);
}

/// Le texte, encodé en pour-cent sur ses octets UTF-8, hors `A-Za-z0-9-._~`.
fn push_encoded(url: &mut String, text: &OsStr) {
    for byte in text.to_string_lossy().bytes() {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            url.push(char::from(byte));
        } else {
            url.push('%');
            url.push(char::from(HEX[usize::from(byte >> 4)]));
            url.push(char::from(HEX[usize::from(byte & 0x0F)]));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(windows)]
    #[test]
    fn a_drive_path_becomes_a_three_slash_url_with_forward_slashes() {
        let url = file_url(Path::new(r"C:\Users\u\Vidéos\clip 1.mp4"));
        assert_eq!(
            url.as_deref(),
            Some("file:///C:/Users/u/Vid%C3%A9os/clip%201.mp4")
        );
        assert_eq!(
            file_url(Path::new(r"\\?\C:\x.mp4")).as_deref(),
            Some("file:///C:/x.mp4")
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_unc_path_puts_the_server_as_the_host_and_encodes_it() {
        let url = file_url(Path::new(r"\\serveur\partage\dir\clip.mp4"));
        assert_eq!(url.as_deref(), Some("file://serveur/partage/dir/clip.mp4"));
        let accented = file_url(Path::new(r"\\hôte\partage\clip.mp4"));
        assert_eq!(
            accented.as_deref(),
            Some("file://h%C3%B4te/partage/clip.mp4"),
            "l'hôte s'encode comme un segment"
        );
    }

    #[cfg(windows)]
    #[test]
    fn a_path_that_is_not_utf8_has_no_url() {
        use std::ffi::OsString;
        use std::os::windows::ffi::OsStringExt;

        // Un substitut haut isolé : un nom que Windows accepte et qui n'a
        // pas de forme UTF-8. `C:\` puis ce nom.
        let name = OsString::from_wide(&[0x0043, 0x003A, 0x005C, 0xD800]);
        assert_eq!(file_url(Path::new(&name)), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_root_path_becomes_a_three_slash_url() {
        let url = file_url(Path::new("/home/u/Vidéos/clip 1.mp4"));
        assert_eq!(
            url.as_deref(),
            Some("file:///home/u/Vid%C3%A9os/clip%201.mp4")
        );
    }

    #[cfg(unix)]
    #[test]
    fn a_path_that_is_not_utf8_has_no_url() {
        use std::os::unix::ffi::OsStrExt;

        // Un octet que l'UTF-8 n'emploie jamais, dans un nom que le système
        // de fichiers accepte.
        let name = OsStr::from_bytes(b"/home/u/\xff.mp4");
        assert_eq!(file_url(Path::new(name)), None);
    }

    #[test]
    fn reserved_characters_are_percent_encoded_in_upper_case() {
        let (path, root) = if cfg!(windows) {
            (r"C:\x\a#b?c%d&e:f.mp4", "file:///C:")
        } else {
            ("/x/a#b?c%d&e:f.mp4", "file://")
        };
        assert_eq!(
            file_url(Path::new(path)),
            Some(format!("{root}/x/a%23b%3Fc%25d%26e%3Af.mp4"))
        );
    }

    #[test]
    fn a_relative_path_is_resolved_under_the_project_dir_and_stays_absolute() {
        let dir = if cfg!(windows) {
            Path::new(r"C:\projets\p")
        } else {
            Path::new("/projets/p")
        };
        let resolved = absolute(Path::new("media/clip.mp4"), dir);
        assert_eq!(resolved, Some(dir.join("media").join("clip.mp4")));
        assert_eq!(
            absolute(dir, Path::new("ailleurs")),
            Some(dir.to_path_buf()),
            "un chemin absolu ne bouge pas"
        );
        assert_eq!(
            absolute(Path::new("clip.mp4"), Path::new("relatif")),
            None,
            "un répertoire relatif ne donne rien d'absolu"
        );
    }
}
