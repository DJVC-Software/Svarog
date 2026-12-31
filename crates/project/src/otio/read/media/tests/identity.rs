//! L'arbitrage entre les deux identités qu'un fichier OTIO porte : celle que
//! l'index rend d'une URL, et celle que `metadata.svarog.media` nomme.

use super::*;

/// Un clip qui ne nomme aucune URL garde l'identité que sa métadonnée porte, et
/// ne demande **rien** au port : relevé sur l'instantané de l'export, les trois
/// clips-média de `fixtures::multitrack()` sortent en `MissingReference.1` et
/// ses deux calques en `GeneratorReference.1`, aucun des cinq avec un
/// `target_url`. Un import qui sonderait « au cas où » ferait tomber cette
/// épreuve.
#[test]
fn a_clip_that_names_no_url_keeps_its_identity_without_asking() -> TestResult {
    let eleven = media_id("11")?;
    let mut resolver = Resolutions::default();
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let mut dropped = Vec::new();
    let wanted = Wanted {
        url: None,
        named: Some(eleven),
    };
    assert_eq!(medias.identity(wanted, AT, &mut dropped), Some(eleven));
    assert_eq!(dropped, Vec::new());
    assert_eq!(resolver.calls(), Vec::<PathBuf>::new());
    Ok(())
}

/// Un média que le port ne résout pas laisse au clip l'identité que le fichier
/// nommait — l'index de l'appelant la porte peut-être encore, et le chargement
/// d'un projet sait retrouver son fichier. Sans identité nommée, le clip n'a
/// aucun média.
#[test]
fn a_media_that_does_not_resolve_keeps_the_identity_the_file_named() -> TestResult {
    let (url, _) = source("plan.mp4");
    let nine = media_id("9")?;
    let mut resolver = Resolutions::default().otherwise(Unresolved::Unreadable);
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let mut dropped = Vec::new();
    let named = Wanted {
        url: Some(&url),
        named: Some(nine),
    };
    assert_eq!(medias.identity(named, AT, &mut dropped), Some(nine));
    let anonymous = Wanted {
        url: Some(&url),
        named: None,
    };
    assert_eq!(medias.identity(anonymous, ELSEWHERE, &mut dropped), None);
    assert_eq!(dropped.len(), 2, "{dropped:?}");
    Ok(())
}

/// Le port résout l'URL vers un autre média que celui que la métadonnée
/// nomme — une source remplacée depuis l'export : le clip joue ce qui est là,
/// et le rapport nomme l'identité perdue. Les deux identités sont recopiées à
/// la main.
#[test]
fn an_url_that_resolves_otherwise_replaces_the_identity_and_says_it() -> TestResult {
    let (url, path) = source("plan.mp4");
    let mut resolver = Resolutions::default().knows(path, media_id("12")?);
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let mut dropped = Vec::new();
    let wanted = Wanted {
        url: Some(&url),
        named: Some(media_id("7")?),
    };
    assert_eq!(
        medias.identity(wanted, AT, &mut dropped),
        Some(media_id("12")?)
    );
    assert_eq!(
        dropped.iter().map(ToString::to_string).collect::<Vec<_>>(),
        ["tracks.children[0].children[0] : identité de média MediaId(7) non portée"]
    );
    Ok(())
}

/// Le port résout l'URL vers le média que la métadonnée nomme : rien n'est
/// perdu, et le rapport reste vide. C'est le cas de l'aller-retour d'un de nos
/// fichiers dont l'index porte encore la source.
#[test]
fn an_url_that_resolves_to_what_the_file_named_says_nothing() -> TestResult {
    let (url, path) = source("plan.mp4");
    let seven = media_id("7")?;
    let mut resolver = Resolutions::default().knows(path, seven);
    let dir = otio_dir();
    let mut medias = Medias::new(&dir, &mut resolver);
    let mut dropped = Vec::new();
    let wanted = Wanted {
        url: Some(&url),
        named: Some(seven),
    };
    assert_eq!(medias.identity(wanted, AT, &mut dropped), Some(seven));
    assert_eq!(dropped, Vec::new());
    Ok(())
}
