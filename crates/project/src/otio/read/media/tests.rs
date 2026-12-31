use std::error::Error as StdError;
use std::path::PathBuf;

use super::*;
use crate::fixtures::Resolutions;
use crate::port::{Anywhere, Unresolved};

type TestResult = Result<(), Box<dyn StdError>>;

/// L'endroit dans le document, celui du premier clip de la première piste.
const AT: &str = "tracks.children[0].children[0]";

/// Celui d'un second clip, sur une autre piste : deux places pour une même
/// source.
const ELSEWHERE: &str = "tracks.children[1].children[0]";

/// Une URL qu'aucun chemin local ne rend, et que le port ne doit jamais voir.
const REMOTE: &str = "https://exemple.test/plan.mp4";

/// Le répertoire du fichier OTIO lu, absolu comme celui d'un fichier qu'on
/// vient d'ouvrir.
fn otio_dir() -> PathBuf {
    if cfg!(windows) {
        PathBuf::from(r"C:\projets\p")
    } else {
        PathBuf::from("/projets/p")
    }
}

/// L'URL `file://` d'un média et le chemin qu'elle désigne, dans la forme de
/// l'OS courant.
fn source(name: &str) -> (String, PathBuf) {
    if cfg!(windows) {
        (
            format!("file:///C:/m/{name}"),
            Path::new(r"C:\m").join(name),
        )
    } else {
        (format!("file:///m/{name}"), Path::new("/m").join(name))
    }
}

/// Le média que `raw` écrit, tel qu'un `metadata.svarog.media` le porte.
fn media_id(raw: &str) -> Result<MediaId, Box<dyn StdError>> {
    Ok(serde_json::from_str(raw)?)
}

/// Le garde d'un appelant qui n'autorise aucun chemin.
struct Nowhere;

impl PathGuard for Nowhere {
    fn allows(&self, path: &Path) -> bool {
        let _ = path;
        false
    }
}

/// L'URL de notre propre export, décodée en chemin, présentée au port, et
/// l'identité que l'index en rend. Le chemin attendu est recopié à la main,
/// et le port dit lequel il a reçu : sans cela, une épreuve passerait sur un
/// import qui résout contre n'importe quoi.
#[test]
fn an_url_is_resolved_against_the_path_it_designates() -> TestResult {
    let (url, path) = if cfg!(windows) {
        (
            "file:///C:/m/plan%201.mp4",
            PathBuf::from(r"C:\m\plan 1.mp4"),
        )
    } else {
        ("file:///m/plan%201.mp4", PathBuf::from("/m/plan 1.mp4"))
    };
    let seven = media_id("7")?;
    let mut resolver = Resolutions::default().knows(path.clone(), seven);
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let mut dropped = Vec::new();
    let wanted = Wanted {
        url: Some(url),
        named: None,
    };
    assert_eq!(medias.identity(wanted, AT, &mut dropped), Some(seven));
    assert_eq!(dropped, Vec::new());
    assert_eq!(resolver.calls(), [path]);
    Ok(())
}

/// Une URL relative se lit contre le répertoire du fichier OTIO : c'est la
/// forme qu'un adaptateur d'un autre logiciel écrit, et notre export n'en
/// écrit jamais.
#[test]
fn a_relative_url_is_read_against_the_directory_of_the_otio_file() -> TestResult {
    let expected = otio_dir().join("media").join("plan.mp4");
    let three = media_id("3")?;
    let mut resolver = Resolutions::default().knows(expected.clone(), three);
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let wanted = Wanted {
        url: Some("media/plan.mp4"),
        named: None,
    };
    let found = medias.identity(wanted, AT, &mut Vec::new());
    assert_eq!(found, Some(three));
    assert_eq!(resolver.calls(), [expected]);
    Ok(())
}

/// Une URL distante n'atteint pas le port : rien n'est téléchargé, rien n'est
/// monté, et c'est ce qui rend l'import jouable sans réseau.
#[test]
fn a_remote_url_never_reaches_the_resolver() {
    let mut resolver = Resolutions::default();
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let mut dropped = Vec::new();
    let wanted = Wanted {
        url: Some(REMOTE),
        named: None,
    };
    assert_eq!(medias.identity(wanted, AT, &mut dropped), None);
    assert_eq!(
        dropped.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["tracks.children[0].children[0] : \
             média « https://exemple.test/plan.mp4 » non résolu"]
    );
    assert_eq!(resolver.calls(), Vec::<PathBuf>::new());
}

/// Un chemin que l'appelant n'autorise pas refuse l'import en un passage, sur le
/// texte entier et avant toute lecture. Le refus ne dit pas si le chemin existe,
/// et il n'a pas de champ : c'est la règle de [`Error::MediaOutsideBounds`].
///
/// Tombe sur : un garde consulté pendant la descente. Le second `target_url` est
/// dans un objet que la lecture ne porterait jamais — une référence d'un schéma
/// inconnu, sous un clip d'une piste imbriquée —, et le passage le voit quand
/// même : le fichier le nomme.
#[test]
fn a_media_outside_the_bounds_refuses_the_whole_text_at_once() -> TestResult {
    let (url, _) = source("plan.mp4");
    let document: Value = serde_json::from_str(&format!(
        r#"{{"OTIO_SCHEMA":"Timeline.1","tracks":{{"children":[
        {{"OTIO_SCHEMA":"Stack.1","children":[{{"OTIO_SCHEMA":"Clip.1",
        "media_reference":{{"OTIO_SCHEMA":"ImageSequenceReference.1",
        "target_url":"{url}"}}}}]}}]}}}}"#
    ))?;
    let refused = bounded(&document, &otio_dir(), &Nowhere)
        .err()
        .ok_or("accepté")?;
    assert!(matches!(refused, Error::MediaOutsideBounds), "{refused:?}");
    assert_eq!(
        refused.to_string(),
        "le fichier nomme un média hors des chemins autorisés"
    );
    // Le même texte, le même garde permissif : plus rien à refuser.
    bounded(&document, &otio_dir(), &Anywhere)?;
    Ok(())
}

/// Les quatre refus du port donnent la **même** entrée de rapport : un texte
/// OTIO ne dit pas si un fichier est là, ni s'il se lit. La phrase attendue
/// est recopiée à la main.
#[test]
fn the_four_refusals_of_the_port_say_the_same_thing() {
    let (url, _) = source("plan.mp4");
    for failure in [
        Unresolved::Missing,
        Unresolved::Unreadable,
        Unresolved::OtherContent,
        Unresolved::IndexClosed,
    ] {
        let mut resolver = Resolutions::default().otherwise(failure);
        let dir = otio_dir();
        let mut medias = Medias::new(&dir, &mut resolver);
        let mut dropped = Vec::new();
        let wanted = Wanted {
            url: Some(&url),
            named: None,
        };
        assert_eq!(
            medias.identity(wanted, AT, &mut dropped),
            None,
            "{failure:?}"
        );
        let said = dropped.iter().map(ToString::to_string).collect::<Vec<_>>();
        let expected = if cfg!(windows) {
            "tracks.children[0].children[0] : média « file:///C:/m/plan.mp4 » non résolu"
        } else {
            "tracks.children[0].children[0] : média « file:///m/plan.mp4 » non résolu"
        };
        assert_eq!(said, [expected], "{failure:?}");
    }
}

/// Deux clips sur une même source : un seul appel au port, et deux clips
/// muets nommés. Une entrée pour deux places ne dirait pas lesquelles.
#[test]
fn an_url_is_asked_once_and_every_place_that_loses_it_is_named() -> TestResult {
    let (url, path) = source("plan.mp4");
    let five = media_id("5")?;
    let mut resolver = Resolutions::default().knows(path.clone(), five);
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let wanted = Wanted {
        url: Some(&url),
        named: None,
    };
    assert_eq!(medias.identity(wanted, AT, &mut Vec::new()), Some(five));
    let again = medias.identity(wanted, ELSEWHERE, &mut Vec::new());
    assert_eq!(again, Some(five));
    assert_eq!(resolver.calls(), [path], "l'URL n'est résolue qu'une fois");

    let mut lost = Resolutions::default();
    let mut medias = Medias::new(&dir, &mut lost);
    let mut dropped = Vec::new();
    assert_eq!(medias.identity(wanted, AT, &mut dropped), None);
    assert_eq!(medias.identity(wanted, ELSEWHERE, &mut dropped), None);
    assert_eq!(
        dropped
            .iter()
            .map(|loss| loss.at.clone())
            .collect::<Vec<_>>(),
        [AT, ELSEWHERE]
    );
    assert_eq!(lost.calls().len(), 1, "{:?}", lost.calls());
    Ok(())
}

mod identity;
