//! Le cycle de vie complet — créer, importer, monter, sauvegarder,
//! fermer, rouvrir — et les deux dates que le fichier porte.
//!
//! Le projet rouvert l'est par un service neuf : rien de ce qui est
//! affirmé après la réouverture ne peut venir de la mémoire du premier.

use std::error::Error as StdError;
use std::fs;
use std::path::Path;

use svarog_project::{Anywhere, Error, Project, ProjectMeta, ProjectService, load, save};
use svarog_timeline::{
    Clip, Editor, Error as TimelineError, HistoryError, Insertion, MediaRef, TimeRange, Timecode,
    TrackKind, fixtures,
};

use crate::{
    APP_VERSION, TestResult, dir_with_ffmpeg, fixtures_dir, new_project, service, shape, temp_dir,
    unix_now,
};

/// Une date d'il y a longtemps — 2023-11-14T22:13:20Z —, telle qu'un
/// fichier écrit à l'époque la porterait.
const AGED: u64 = 1_700_000_000;

/// La version qui a écrit ce fichier-là, et que le service qui le rouvre
/// n'annonce pas.
const FIRST_VERSION: &str = "0.0.0";

/// Le critère d'acceptation du ticket : un projet créé, un média importé,
/// un clip inséré, sauvegardé, fermé, rouvert — la timeline est la même,
/// l'historique est vide.
#[test]
fn a_reopened_project_keeps_its_timeline_and_starts_with_an_empty_history() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("cycle")? else {
        return Ok(());
    };
    let path = dir.join("projet.svarog");
    let (mut first, media) = cut_of_one_clip(&dir, &path)?;
    let edited = shape(first.editor()?.timeline())?;
    first.save()?;
    first.close();

    let mut second = service(&dir)?;
    let report = second.open(&path, &[])?;
    assert_eq!(report.violations, []);
    assert_eq!(report.missing, [], "le média est là où le fichier le dit");
    assert!(
        !report.autosave_available,
        "la sauvegarde explicite a effacé la sauvegarde automatique"
    );
    assert_eq!(
        shape(second.editor()?.timeline())?,
        edited,
        "la timeline rouverte est celle qui a été sauvegardée"
    );
    assert_eq!(
        second.media().index().media_ref(media.id),
        Some(media),
        "le média garde son identifiant et sa description"
    );
    let nothing = second.command(Editor::undo);
    assert!(
        matches!(
            &nothing,
            Err(Error::Command {
                source: TimelineError::History(HistoryError::NothingToUndo)
            })
        ),
        "{nothing:?} : le fichier porte la timeline, pas ce qu'on lui a fait"
    );
    second.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le générateur d'identifiants du projet est celui de sa timeline : un
/// seul compteur pour les sept familles, un média et une piste ne peuvent
/// pas porter le même nombre, et c'est le fichier de la timeline qui le
/// garde — aucune clé de plus à la racine, donc aucune version de schéma.
#[test]
fn media_and_tracks_draw_from_the_single_generator_the_file_keeps() -> TestResult {
    let Some(dir) = dir_with_ffmpeg("generateur")? else {
        return Ok(());
    };
    let path = dir.join("projet.svarog");
    let mut first = service(&dir)?;
    first.new_project(new_project("Générateur")?, &path)?;

    let video = first.import_media(&fixtures_dir().join("testsrc-720p-noaudio-5s.mp4"))?;
    let track = first.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    let sound = first.import_media(&fixtures_dir().join("sine-440-10s.wav"))?;
    assert_eq!(
        format!("{:?} {:?} {:?}", video.id, track, sound.id),
        "MediaId(0) TrackId(1) MediaId(2)",
        "un import et une piste tirent du même compteur"
    );
    first.save()?;
    first.close();

    let mut reopened = service(&dir)?;
    reopened.open(&path, &[])?;
    let next = reopened.command(|editor| editor.add_track(TrackKind::Audio, "A1"))?;
    assert_eq!(
        format!("{next:?}"),
        "TrackId(3)",
        "le compteur a traversé le fichier, rien ne ressert"
    );
    reopened.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le second critère d'acceptation : `save` remet `modified_at` à
/// l'instant du système avant d'écrire.
///
/// Le projet ouvert porte une date d'il y a des années : une sauvegarde
/// qui écrirait le projet tel qu'elle le reçoit la laisserait très loin de
/// l'encadrement.
#[test]
fn the_modified_at_read_back_after_a_save_falls_between_the_instants_around_it() -> TestResult {
    let dir = temp_dir("horloge")?;
    let path = dir.join("projet.svarog");
    save(&aged_project("Horloge")?, &path)?;

    let mut service = service(&dir)?;
    service.open(&path, &[])?;
    let before = unix_now()?;
    service.save()?;
    let after = unix_now()?;

    let metadata = load(&path, &[], &Anywhere)?.project.metadata;
    assert!(
        (before..=after).contains(&metadata.modified_at),
        "modified_at {} hors de [{before}, {after}]",
        metadata.modified_at
    );
    assert_eq!(
        metadata.created_at, AGED,
        "la date de création ne bouge pas"
    );
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// `app_version` dit quel logiciel a écrit le fichier *en dernier* : une
/// sauvegarde la remet à celle du service qui écrit, et non à celle que le
/// fichier portait.
///
/// Le projet ouvert a été écrit par une autre version, que le service qui
/// le rouvre n'annonce pas : une sauvegarde qui écrirait le projet tel
/// qu'elle le reçoit laisserait la première.
#[test]
fn a_save_stamps_the_version_of_the_service_that_wrote_it() -> TestResult {
    let dir = temp_dir("version")?;
    let path = dir.join("projet.svarog");
    save(&aged_project("Version")?, &path)?;
    assert_eq!(
        load(&path, &[], &Anywhere)?.project.metadata.app_version,
        FIRST_VERSION,
        "le fichier de départ porte la version qui l'a écrit"
    );
    assert_ne!(FIRST_VERSION, APP_VERSION, "sinon il n'y a rien à prouver");

    let mut service = service(&dir)?;
    service.open(&path, &[])?;
    service.save()?;

    assert_eq!(
        load(&path, &[], &Anywhere)?.project.metadata.app_version,
        APP_VERSION,
        "le fichier porte la version du service qui vient d'écrire"
    );
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un projet neuf n'a pas de date à hériter : les deux viennent de
/// l'horloge du système.
#[test]
fn a_new_project_takes_both_dates_from_the_system_clock() -> TestResult {
    let dir = temp_dir("dates")?;
    let path = dir.join("projet.svarog");
    let mut service = service(&dir)?;

    let before = unix_now()?;
    service.new_project(new_project("Dates")?, &path)?;
    let after = unix_now()?;
    service.save()?;

    let metadata = load(&path, &[], &Anywhere)?.project.metadata;
    assert!(
        (before..=after).contains(&metadata.created_at),
        "created_at {} hors de [{before}, {after}]",
        metadata.created_at
    );
    assert!(
        metadata.created_at <= metadata.modified_at,
        "une sauvegarde suit la création"
    );
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un projet neuf en `path`, servi depuis `dir` : un média importé, une
/// piste vidéo, et deux secondes de ce média posées à zéro. Rend le
/// service, projet ouvert, et le média tel que la timeline le voit.
fn cut_of_one_clip(
    dir: &Path,
    path: &Path,
) -> Result<(ProjectService, MediaRef), Box<dyn StdError>> {
    let mut service = service(dir)?;
    service.new_project(new_project("Cycle")?, path)?;
    let imported = service.import_media(&fixtures_dir().join("testsrc-720p-noaudio-5s.mp4"))?;
    let media = service
        .media()
        .index()
        .media_ref(imported.id)
        .ok_or("média absent de l'index")?;
    let track = service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    let zero = Timecode::new(0, 1)?;
    let source = TimeRange::new(zero, Timecode::new(2, 1)?)?;
    service.command(|editor| {
        let clip = Clip::new(editor.fresh()?, &media, source, zero)?;
        editor.insert(
            clip,
            Insertion {
                track,
                at: zero,
                ripple_all_tracks: false,
            },
        )
    })?;
    Ok((service, media))
}

/// Un projet écrit il y a longtemps par une autre version du logiciel,
/// sur la timeline de référence à deux clips.
fn aged_project(name: &str) -> Result<Project, Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: name.to_owned(),
        created_at: AGED,
        modified_at: AGED,
        app_version: FIRST_VERSION.to_owned(),
    };
    Ok(Project::new(metadata, fixtures::simple_cut()?))
}
