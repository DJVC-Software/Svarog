use super::*;

/// Le répertoire du fichier OTIO, celui contre lequel une URL relative se
/// lit. Absolu, comme celui d'un fichier qu'on vient de lire.
fn otio_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\projets\p")
    } else {
        PathBuf::from("/projets/p")
    }
}

/// Le répertoire des médias de ces épreuves, dans la forme de l'OS puis dans
/// celle de l'URL que notre export en écrit.
fn media_dir() -> (&'static str, &'static str) {
    if cfg!(windows) {
        (r"C:\m", "file:///C:/m")
    } else {
        ("/m", "file:///m")
    }
}

/// Le chemin local de `url`, lu contre le répertoire du fichier OTIO.
fn read(url: &str) -> Option<PathBuf> {
    local(url, &otio_dir())
}

/// L'URL du média `name` sous le répertoire des médias, et le chemin attendu.
fn media(name: &str) -> (String, PathBuf) {
    let (dir, prefix) = media_dir();
    (format!("{prefix}/{name}"), Path::new(dir).join(name))
}

/// La forme que notre export écrit — accents et espaces en pour-cent,
/// chiffres en majuscules —, relue comme le chemin dont elle vient. Les deux
/// attendus sont recopiés à la main, non repassés par `otio/url.rs` : un
/// aller-retour par la fonction inverse passerait encore si les deux
/// partageaient le même décalage.
#[cfg(windows)]
#[test]
fn a_file_url_of_our_own_export_comes_back_as_the_path_it_was_written_from() {
    let url = "file:///C:/Users/u/Vid%C3%A9os/clip%201.mp4";
    assert_eq!(
        read(url),
        Some(PathBuf::from(r"C:\Users\u\Vidéos\clip 1.mp4"))
    );
}

/// La même, sous un système à racine unique.
#[cfg(unix)]
#[test]
fn a_file_url_of_our_own_export_comes_back_as_the_path_it_was_written_from() {
    let url = "file:///home/u/Vid%C3%A9os/clip%201.mp4";
    assert_eq!(read(url), Some(PathBuf::from("/home/u/Vidéos/clip 1.mp4")));
}

/// La RFC 3986 § 2.1 impose les majuscules à qui **écrit** ; qui lit accepte
/// les deux. `urllib`, par quoi les adaptateurs OTIO en Python écrivent leurs
/// URL, produit des minuscules.
#[test]
fn lower_case_percent_digits_are_read_like_upper_case_ones() {
    let (dir, prefix) = media_dir();
    let expected = Some(Path::new(dir).join("été.mp4"));
    assert_eq!(read(&format!("{prefix}/%c3%a9t%c3%a9.mp4")), expected);
    assert_eq!(read(&format!("{prefix}/%C3%A9t%C3%A9.mp4")), expected);
}

/// Les trois formes d'hôte que la RFC 8089 dit équivalentes désignent le même
/// fichier : hôte vide, `localhost`, et pas d'autorité du tout.
#[test]
fn an_empty_host_localhost_and_no_authority_name_the_same_file() {
    let (url, expected) = media("plan.mp4");
    let without_authority = url.replacen("file://", "file:", 1);
    let at_localhost = url.replacen("file://", "file://localhost", 1);
    assert_eq!(read(&url), Some(expected.clone()));
    assert_eq!(read(&without_authority), Some(expected.clone()));
    assert_eq!(read(&at_localhost), Some(expected));
}

/// Un hôte nommé est le serveur d'un chemin UNC, et son nom se décode comme
/// un segment — la forme qu'`otio/url.rs` écrit d'un `\\serveur\partage`.
#[cfg(windows)]
#[test]
fn a_named_host_is_the_server_of_a_unc_path() {
    assert_eq!(
        read("file://serveur/partage/dir/clip.mp4"),
        Some(PathBuf::from(r"\\serveur\partage\dir\clip.mp4"))
    );
    assert_eq!(
        read("file://h%C3%B4te/partage/clip.mp4"),
        Some(PathBuf::from(r"\\hôte\partage\clip.mp4"))
    );
}

/// Ailleurs que sous Windows, un hôte nommé est une machine distante : rien
/// n'est local, et rien n'est monté pour aller voir.
#[cfg(unix)]
#[test]
fn a_named_host_has_no_local_path() {
    assert_eq!(read("file://serveur/partage/clip.mp4"), None);
}

/// Un schéma qui nomme une machine n'a pas de chemin local, et le port ne
/// doit jamais en voir un : c'est ce qui rend le critère jouable sans réseau.
#[test]
fn a_remote_url_has_no_local_path() {
    for url in [
        "https://exemple.test/plan.mp4",
        "http://exemple.test/plan.mp4",
        "s3://seau/plan.mp4",
        "rtmp://exemple.test/direct",
        "smb://serveur/partage/plan.mp4",
    ] {
        assert_eq!(read(url), None, "{url}");
    }
}

/// Un chemin nu n'est pas une URI : son `%20` est un nom de fichier, et le
/// décoder ouvrirait un autre fichier. Relatif, il se lit contre le
/// répertoire du fichier OTIO.
#[test]
fn a_bare_path_is_read_as_a_path_and_never_decoded() {
    assert_eq!(
        read("media/plan%201.mp4"),
        Some(otio_dir().join("media").join("plan%201.mp4"))
    );
    let (dir, _) = media_dir();
    let absolute = Path::new(dir).join("plan.mp4");
    let written = absolute.to_string_lossy().into_owned();
    assert_eq!(read(&written), Some(absolute));
}

/// Un `C:` de tête est un lecteur, pas un schéma : aucun schéma d'une lettre
/// n'est enregistré, et un adaptateur qui écrit un chemin nu écrit celui-là.
#[cfg(windows)]
#[test]
fn a_drive_letter_is_not_a_scheme() {
    assert_eq!(
        read("C:/plans/a.mp4"),
        Some(PathBuf::from(r"C:\plans\a.mp4"))
    );
}

/// Un segment dont le décodage rend un séparateur nomme deux segments que
/// personne n'a écrits.
#[test]
fn a_segment_that_hides_a_separator_is_refused() {
    let (_, prefix) = media_dir();
    assert_eq!(read(&format!("{prefix}/a%2Fb.mp4")), None);
    assert_eq!(read(&format!("{prefix}/a%5Cb.mp4")), None);
}

/// Remonter d'un répertoire sort de l'arborescence que l'URL désigne : un
/// garde qui borne par préfixe accepterait `<racine>/../secret.mp4`. Refusé
/// écrit tel quel comme encodé, et dans un chemin nu comme dans une URL.
#[test]
fn a_path_that_climbs_out_of_its_directory_is_refused() {
    let (_, prefix) = media_dir();
    assert_eq!(read(&format!("{prefix}/../secret.mp4")), None);
    assert_eq!(read(&format!("{prefix}/%2E%2E/secret.mp4")), None);
    assert_eq!(read("../secret.mp4"), None);
}

/// Un `%` qui n'est pas suivi de deux chiffres hexadécimaux n'est pas une
/// URL : le prendre pour un pour-cent littéral ouvrirait un fichier que
/// personne n'a nommé.
#[test]
fn a_percent_that_is_not_an_escape_is_refused() {
    let (_, prefix) = media_dir();
    assert_eq!(read(&format!("{prefix}/plan%zz.mp4")), None);
    assert_eq!(read(&format!("{prefix}/plan%2.mp4")), None);
    assert_eq!(read(&format!("{prefix}/plan%.mp4")), None);
}

/// Des octets qui ne sont pas de l'UTF-8 n'ont pas de chemin : les remplacer
/// par U+FFFD désignerait un autre fichier, comme à l'écriture.
#[test]
fn a_segment_that_is_not_utf8_is_refused() {
    let (_, prefix) = media_dir();
    assert_eq!(read(&format!("{prefix}/plan%FF.mp4")), None);
}

/// Un segment vide ne nomme rien, et un hôte sans chemin non plus.
#[test]
fn an_empty_segment_names_nothing() {
    let (_, prefix) = media_dir();
    assert_eq!(read(&format!("{prefix}//plan.mp4")), None);
    assert_eq!(read(&format!("{prefix}/plan.mp4/")), None);
    assert_eq!(read("file://serveur"), None);
}

/// Un chemin qui reste relatif n'a pas de chemin local : ouvert depuis le
/// répertoire courant du processus qui sert, il désignerait ce que personne
/// n'a déclaré.
#[test]
fn a_path_that_stays_relative_is_refused() {
    assert_eq!(local("plan.mp4", Path::new("relatif")), None);
    assert_eq!(local("file:plan.mp4", Path::new("")), None);
}
