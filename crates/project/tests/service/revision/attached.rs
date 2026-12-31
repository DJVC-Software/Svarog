//! Ce qui s'ajoute au projet hors du montage : une piste de sous-titres,
//! un média. Seuls les imports demandent ffmpeg et les fixtures.

use std::fs;
use std::sync::Arc;
use std::time::Duration;

use svarog_media::{FfmpegThumbnailer, ThumbnailFormat};
use svarog_project::{Error, LanguageTag, SubtitleMode, SubtitleTrack};

use super::opened;
use crate::{
    HAND_WRITTEN, TestResult, dir_with_ffmpeg, fixtures_dir, media_deps, new_project, service_with,
    temp_dir,
};

/// La vidéo des tests d'import : 720p, sans proxy sous la politique du
/// harnais.
const CLIP: &str = "testsrc-720p-noaudio-5s.mp4";

fn sidecar() -> SubtitleTrack {
    SubtitleTrack {
        mode: SubtitleMode::Sidecar,
    }
}

/// Tue : l'attache qui n'avance pas la révision.
#[test]
fn attaching_subtitles_moves_the_revision() -> TestResult {
    let dir = temp_dir("revision-sous-titres")?;
    let mut service = opened(&dir)?;
    let revision = service.revision();
    service.attach_subtitles(LanguageTag::parse("sr")?, sidecar(), HAND_WRITTEN)?;
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : la révision avancée avant que le texte soit jugé.
#[test]
fn refused_subtitles_leave_the_revision() -> TestResult {
    let dir = temp_dir("revision-sous-titres-refus")?;
    let mut service = opened(&dir)?;
    let revision = service.revision();
    let refused = service.attach_subtitles(LanguageTag::parse("sr")?, sidecar(), "pas du SubRip");
    assert!(
        matches!(&refused, Err(Error::InvalidSubtitles { .. })),
        "{refused:?}"
    );
    assert_eq!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : l'import qui n'avance pas la révision.
#[test]
fn an_import_that_indexes_a_media_moves_the_revision() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("revision-import")? else {
        return Ok(());
    };
    let mut service = opened(&dir)?;
    let revision = service.revision();
    service.import_media(&fixtures_dir().join(CLIP))?;
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un contenu déjà indexé, réimporté du chemin qu'il porte, ne change rien
/// à l'index ; réimporté d'ailleurs, il prend ce chemin.
///
/// Tue : la révision avancée sur tout import qui aboutit, et celle qui ne
/// voit pas un chemin réécrit.
#[test]
fn a_reimport_moves_the_revision_only_from_another_path() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("revision-reimport")? else {
        return Ok(());
    };
    let elsewhere = dir.join(CLIP);
    fs::copy(fixtures_dir().join(CLIP), &elsewhere)?;
    let mut service = opened(&dir)?;
    let first = service.import_media(&fixtures_dir().join(CLIP))?;
    let revision = service.revision();
    let again = service.import_media(&fixtures_dir().join(CLIP))?;
    assert_eq!(again.id, first.id, "le même contenu");
    assert_eq!(service.revision(), revision, "rien n'a changé");
    service.import_media(&elsewhere)?;
    assert_ne!(service.revision(), revision, "le chemin a changé");
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un fichier absent est refusé à la sonde, l'index intact.
///
/// Tue : la révision avancée sur tout import, refusé ou non.
#[test]
fn a_refused_import_leaves_the_revision() -> TestResult {
    let dir = temp_dir("revision-import-refus")?;
    let mut service = opened(&dir)?;
    let revision = service.revision();
    let refused = service.import_media(&dir.join("absent.mp4"));
    assert!(matches!(&refused, Err(Error::Media { .. })), "{refused:?}");
    assert_eq!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une vignette demandée à un ffmpeg qui n'existe pas échoue après la
/// sonde et l'empreinte : l'import est refusé, le média reste indexé.
///
/// Tue : la révision avancée sur le seul succès de l'import.
#[test]
fn an_import_refused_after_indexing_still_moves_the_revision() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("revision-import-entame")? else {
        return Ok(());
    };
    let mut deps = media_deps(&dir)?;
    deps.thumbnails = Arc::new(FfmpegThumbnailer::new(
        dir.join("ffmpeg-absent"),
        ThumbnailFormat::Png,
        Duration::from_secs(60),
    ));
    deps.policy.thumbnails = true;
    let mut service = service_with(deps)?;
    service.new_project(new_project("Vignette")?, &dir.join("projet.svarog"))?;
    let revision = service.revision();
    let refused = service.import_media(&fixtures_dir().join(CLIP));
    assert!(matches!(&refused, Err(Error::Media { .. })), "{refused:?}");
    assert_eq!(
        service.media().index().iter().len(),
        1,
        "le média est indexé"
    );
    assert_ne!(service.revision(), revision);
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
