//! Éditer le contenu d'un bloc imbriqué (SV-526) : un geste dans le bloc
//! change son contenu sous le même identifiant, en un pas de
//! l'historique du projet, que le retour et la reprise remettent.

use std::fs;

use svarog_project::ProjectService;
use svarog_timeline::{Clip, ClipId, Editor, Insertion, MediaId, TimeRange, Timecode, TrackKind};

use crate::{TestResult, dir_with_ffmpeg, fixtures_dir, new_project, service};

/// Un projet où deux secondes d'un média, posées à zéro sur V1, sont
/// devenues un bloc. Rend le service, le bloc et son média.
fn with_block(
    dir: &std::path::Path,
) -> Result<(ProjectService, ClipId, MediaId), Box<dyn std::error::Error>> {
    let mut service = service(dir)?;
    service.new_project(new_project("Bloc")?, &dir.join("projet.svarog"))?;
    let imported = service.import_media(&fixtures_dir().join("testsrc-720p-noaudio-5s.mp4"))?;
    let media = service
        .media()
        .index()
        .media_ref(imported.id)
        .ok_or("média absent")?;
    let track = service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    let source = TimeRange::new(Timecode::ZERO, Timecode::new(2, 1)?)?;
    let clip = service.command(|editor| {
        let clip = Clip::new(editor.fresh()?, &media, source, Timecode::ZERO)?;
        let id = clip.id;
        let at = Insertion {
            track,
            at: Timecode::ZERO,
            ripple_all_tracks: false,
        };
        editor.insert(clip, at)?;
        Ok(id)
    })?;
    let (block, nested) = service.nest(&[clip])?;
    Ok((service, block, nested))
}

/// La durée du contenu du bloc `media`.
fn lasts(service: &ProjectService, media: MediaId) -> Result<Timecode, Box<dyn std::error::Error>> {
    let nested = service.media().index().nested(media).ok_or("bloc perdu")?;
    Ok(nested.nest.duration())
}

/// Tue : un geste dans le bloc qui écrirait la timeline du projet, ou qui
/// ne poserait pas de pas, ou dont le retour ne remettrait pas le contenu.
#[test]
fn a_gesture_in_a_block_is_one_step_that_undo_and_redo_put_back() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("block-edit")? else {
        return Ok(());
    };
    let (mut project, block, media) = with_block(&dir)?;
    let steps = project.editor()?.history_position();
    let track = project.block_timeline(media)?.tracks()[0].id();
    let at = Timecode::new(1, 1)?;
    project.command_in(media, |editor| editor.split(track, at))?;
    assert_eq!(project.editor()?.history_position(), steps + 1, "un pas");
    let inside = project.block_timeline(media)?;
    assert_eq!(inside.tracks()[0].clips().len(), 2, "le contenu est coupé");
    let (_, still) = project
        .editor()?
        .timeline()
        .clip(block)
        .ok_or("bloc perdu")?;
    assert_eq!(still.media, media, "le bloc cite le même média");
    let note = project.command(|editor| {
        editor.undo()?;
        Ok(editor.undone_annex().map(str::to_owned))
    })?;
    assert_eq!(
        project.restore_nest(&note.ok_or("aucune annexe")?)?,
        Some(media)
    );
    assert_eq!(project.block_timeline(media)?.tracks()[0].clips().len(), 1);
    let note = project.command(|editor| {
        editor.redo()?;
        Ok(editor.redone_annex().map(str::to_owned))
    })?;
    project.restore_nest(&note.ok_or("aucune annexe")?)?;
    assert_eq!(project.block_timeline(media)?.tracks()[0].clips().len(), 2);
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : un clip posé dans un bloc sous l'identifiant d'un clip du
/// montage, ou un contenu vidé qui serait écrit.
#[test]
fn a_block_draws_fresh_ids_from_the_project_and_refuses_to_be_emptied() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("block-ids")? else {
        return Ok(());
    };
    let (mut project, block, media) = with_block(&dir)?;
    let before = lasts(&project, media)?;
    let track = project.block_timeline(media)?.tracks()[0].id();
    let drawn: ClipId = project.command_in(media, Editor::fresh)?;
    assert!(drawn > block, "tiré au-delà des clips du montage");
    let next: ClipId = project.command(Editor::fresh)?;
    assert!(next > drawn, "le générateur est revenu au projet");
    let emptied = project.command_in(media, |editor| {
        editor.remove_track(track);
        Ok(())
    });
    assert!(emptied.is_err(), "un bloc sans clip est refusé");
    assert_eq!(lasts(&project, media)?, before, "rien n'est écrit");
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Tue : un média qui n'est pas un bloc, édité comme s'il en était un.
#[test]
fn editing_a_media_that_is_no_block_is_refused() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("block-none")? else {
        return Ok(());
    };
    let (mut project, _, media) = with_block(&dir)?;
    let steps = project.editor()?.history_position();
    let other: MediaId = project.command(Editor::fresh)?;
    assert!(project.command_in(other, |_| Ok(())).is_err());
    assert!(project.block_timeline(other).is_err());
    assert_eq!(project.editor()?.history_position(), steps);
    assert!(lasts(&project, media).is_ok());
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
