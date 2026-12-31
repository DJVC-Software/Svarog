//! `target_url` : le chemin local qu'il désigne, ou rien du tout.
//!
//! Le miroir d'`otio/url.rs`, qui écrit `file:///C:/Users/u/clip%201.mp4`
//! d'un chemin absolu, mais pas sa réciproque : ce qui s'écrit est une
//! forme, ce qui se lit en est plusieurs. Sont lus ici, et eux seuls :
//!
//! - `file:///C:/…` et `file:///home/…`, l'hôte vide de la RFC 8089 ;
//! - `file://localhost/…`, que la même RFC dit équivalent à l'hôte vide ;
//! - `file://serveur/partage/…`, un chemin UNC **sous Windows seulement** —
//!   c'est la forme que notre export écrit d'un `\\serveur\partage` ;
//! - `file:/C:/…` et `file:x/y`, sans autorité, que la RFC 8089 § 2 tolère ;
//! - un chemin nu, absolu ou relatif au répertoire du fichier OTIO, que les
//!   adaptateurs d'autres logiciels écrivent.
//!
//! Tout le reste n'a **pas** de chemin local : `http`, `https`, `s3`, `rtmp`
//! nomment une machine, pas un fichier, et un hôte nommé ailleurs que sous
//! Windows aussi. Rien n'est téléchargé, rien n'est monté : le port de
//! résolution ne reçoit que des chemins, et c'est ce qui rend le critère du
//! ticket jouable sans réseau.
//!
//! **Le décodage pour-cent ne vaut que pour une URL.** `%20` s'y lit comme
//! une espace, en majuscules comme en minuscules (RFC 3986 § 2.1 impose les
//! majuscules à qui écrit, non à qui lit). Dans un chemin nu, `%20` est un
//! nom de fichier : ce n'est pas une URI, et le décoder ouvrirait un autre
//! fichier. Un `%` qui n'est pas suivi de deux chiffres hexadécimaux n'est
//! donc pas une URL valide, et il est refusé plutôt que pris pour lui-même.
//!
//! **Ce qui est refusé l'est pour une raison de frontière, pas de forme :**
//! un segment dont le décodage rend un séparateur (`%2F`, `%5C`) nomme deux
//! segments que personne n'a écrits, et un chemin qui remonte d'un
//! répertoire (`..`) sort de l'arborescence que l'URL désigne — un garde qui
//! borne par préfixe accepterait `<racine>/../secret.mp4`. Les deux sont
//! jugés ici, avant que le garde et le port ne voient un chemin.

use std::path::{Component, Path, PathBuf};

/// L'hôte que la RFC 8089 dit équivalent à l'hôte vide.
const LOCALHOST: &str = "localhost";

/// Le chemin local que `url` désigne, résolu contre `otio_dir` s'il est
/// relatif ; `None` si aucun chemin local ne lui correspond.
pub(super) fn local(url: &str, otio_dir: &Path) -> Option<PathBuf> {
    let Some((scheme, rest)) = split_scheme(url) else {
        return resolved(url, otio_dir);
    };
    // Une lettre seule est le lecteur d'un chemin Windows nu, `C:/plans/a.mp4`,
    // et non un schéma : la RFC 3986 en autorise d'une lettre, aucun n'est
    // enregistré, et un adaptateur qui écrit un chemin nu écrit celui-là.
    if scheme.len() == 1 {
        return resolved(url, otio_dir);
    }
    if !scheme.eq_ignore_ascii_case("file") {
        return None;
    }
    let (host, path) = authority(rest);
    resolved(&under(host, path)?, otio_dir)
}

/// Le schéma de `url` et ce qui suit son `:` ; `None` si `url` n'en porte pas.
///
/// Un schéma commence par une lettre et se poursuit en lettres, chiffres,
/// `+`, `-` et `.` (RFC 3986 § 3.1). Le `:` d'un `C:` de lecteur en est un au
/// sens de cette grammaire, et c'est [`local`] qui tranche ; celui d'un nom de
/// fichier vient après un séparateur, donc trop tard pour en être un.
fn split_scheme(url: &str) -> Option<(&str, &str)> {
    let cut = url.find([':', '/', '\\'])?;
    let (scheme, rest) = url.split_at(cut);
    let rest = rest.strip_prefix(':')?;
    if !scheme.starts_with(|first: char| first.is_ascii_alphabetic()) {
        return None;
    }
    let named_well = scheme
        .bytes()
        .all(|byte| byte.is_ascii_alphanumeric() || b"+-.".contains(&byte));
    named_well.then_some((scheme, rest))
}

/// L'hôte et le chemin de ce qui suit `file:`, le chemin gardant le `/` de sa
/// racine quand il en a une.
fn authority(rest: &str) -> (&str, &str) {
    let Some(after) = rest.strip_prefix("//") else {
        // `file:/C:/x` et `file:x` : pas d'autorité, tout est le chemin.
        return ("", rest);
    };
    match after.find('/') {
        Some(cut) => after.split_at(cut),
        // `file://serveur` : un hôte, et aucun chemin.
        None => (after, ""),
    }
}

/// Le chemin local sous l'hôte `host`, ses segments décodés ; `None` si
/// l'hôte n'est pas cette machine ou si un segment ne nomme pas un segment.
fn under(host: &str, path: &str) -> Option<String> {
    if !host.is_empty() && !host.eq_ignore_ascii_case(LOCALHOST) {
        // Un hôte nommé est le serveur d'un chemin UNC — la forme
        // qu'`otio/url.rs` écrit d'un `\\serveur\partage`. Ailleurs que sous
        // Windows, un hôte est une machine distante et rien n'est local.
        if !cfg!(windows) {
            return None;
        }
        return Some(format!("//{}{}", percent_decoded(host)?, segments(path)?));
    }
    let text = segments(path)?;
    match text.strip_prefix('/') {
        // `/C:/x` : sous Windows c'est le lecteur qui porte la racine, et un
        // chemin qui commence par `/` y est relatif au lecteur courant. Ailleurs,
        // `C:` est un nom de répertoire comme un autre et retirer la racine
        // désignerait un fichier que l'URL n'a pas nommé — la même condition
        // que la branche UNC ci-dessus, pour la même raison.
        Some(rest) if cfg!(windows) && is_drive(rest) => Some(rest.to_owned()),
        _ => Some(text),
    }
}

/// Les segments de `path`, décodés et rejoints par `/`, le `/` de la racine
/// gardé ; `None` si un segment est vide, ne se décode pas ou cache un
/// séparateur.
fn segments(path: &str) -> Option<String> {
    let (root, rest) = match path.strip_prefix('/') {
        Some(rest) => ("/", rest),
        None => ("", path),
    };
    let mut text = String::from(root);
    for (index, segment) in rest.split('/').enumerate() {
        let decoded = percent_decoded(segment)?;
        if decoded.is_empty() || decoded.contains(['/', '\\']) {
            return None;
        }
        if index > 0 {
            text.push('/');
        }
        text.push_str(&decoded);
    }
    Some(text)
}

/// `text`, ses échappements pour-cent rendus en octets puis relus en UTF-8 ;
/// `None` si un `%` n'est pas suivi de deux chiffres hexadécimaux, ou si les
/// octets obtenus ne sont pas de l'UTF-8 — les remplacer par U+FFFD
/// désignerait un autre fichier, comme à l'écriture (`otio/url.rs`).
fn percent_decoded(text: &str) -> Option<String> {
    let bytes = text.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut index = 0;
    while index < bytes.len() {
        let byte = bytes[index];
        if byte != b'%' {
            out.push(byte);
            index += 1;
            continue;
        }
        let pair = text.get(index + 1..index + 3)?;
        if !pair.bytes().all(|digit| digit.is_ascii_hexdigit()) {
            return None;
        }
        out.push(u8::from_str_radix(pair, 16).ok()?);
        index += 3;
    }
    String::from_utf8(out).ok()
}

/// `C:` ou `C:/…` : un lecteur Windows, qui porte la racine du chemin.
fn is_drive(text: &str) -> bool {
    let mut chars = text.chars();
    let (Some(letter), Some(colon)) = (chars.next(), chars.next()) else {
        return false;
    };
    letter.is_ascii_alphabetic() && colon == ':' && matches!(chars.next(), None | Some('/'))
}

/// `text` en chemin : lui-même s'il est absolu, sinon sous `otio_dir` ;
/// `None` s'il remonte d'un répertoire ou s'il n'est toujours pas absolu.
///
/// Un chemin relatif qui arrive au port serait ouvert depuis le répertoire
/// courant du processus qui sert, que personne n'a déclaré : c'est le refus
/// que l'export prononce dans l'autre sens (`otio/url.rs`, `absolute`).
fn resolved(text: &str, otio_dir: &Path) -> Option<PathBuf> {
    let path = Path::new(text);
    if path.components().any(|part| part == Component::ParentDir) {
        return None;
    }
    if path.is_absolute() {
        return Some(path.to_path_buf());
    }
    // Une racine sans être absolu, c'est le chemin d'un autre système :
    // `/home/u/a.mp4` sous Windows, où `Path::join` écrase le lecteur du
    // répertoire du fichier et fabriquerait `C:\home\u\a.mp4` — un chemin que
    // personne n'a écrit, et que le port irait sonder.
    if path.has_root() {
        return None;
    }
    let under = otio_dir.join(path);
    under.is_absolute().then_some(under)
}

#[cfg(test)]
mod tests;
