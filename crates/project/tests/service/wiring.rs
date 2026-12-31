//! Ce que le service câble entre les pièces des tickets précédents : la
//! sauvegarde automatique derrière chaque commande, le verrou tenu le
//! temps d'une ouverture, et les refus d'un service qui ne sert aucun
//! projet.
//!
//! Aucun de ces tests n'importe : ils ne demandent donc pas de ffmpeg.

use std::fs;
use std::path::Path;

use svarog_project::{Anywhere, Error, LanguageTag, SubtitleMode, SubtitleTrack, load};
use svarog_timeline::{Editor, TrackKind};

use crate::{HAND_WRITTEN, TestResult, new_project, service, set_modified, srt_path, temp_dir};

/// La première commande après une ouverture écrit sans attendre
/// l'intervalle : c'est elle qui rend le fichier de projet incomplet.
#[test]
fn a_command_writes_the_autosave_and_an_explicit_save_removes_it() -> TestResult {
    let dir = temp_dir("autosave")?;
    let path = dir.join("projet.svarog");
    let autosave = dir.join("projet.autosave.svarog");
    let mut service = service(&dir)?;
    service.new_project(new_project("Sauvegarde")?, &path)?;
    assert!(
        !autosave.exists(),
        "aucune commande n'a eu lieu, il n'y a rien à garder"
    );

    service.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    let kept = load(&autosave, &[], &Anywhere)?.project;
    assert_eq!(
        kept.timeline.tracks().len(),
        1,
        "la sauvegarde automatique porte ce que la commande a fait"
    );
    assert!(!path.exists(), "et ne touche pas le fichier de projet");

    service.save()?;
    assert!(path.is_file());
    assert!(
        !autosave.exists(),
        "une sauvegarde explicite la rend caduque"
    );
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une commande refusée n'écrit rien : la timeline ne garde rien d'une
/// opération refusée, et il n'y a donc rien de neuf à garder.
#[test]
fn a_refused_command_reports_the_domain_rule_and_keeps_nothing() -> TestResult {
    let dir = temp_dir("refus")?;
    let path = dir.join("projet.svarog");
    let mut service = service(&dir)?;
    service.new_project(new_project("Refus")?, &path)?;

    let refused = service.command(Editor::undo);
    assert!(
        matches!(&refused, Err(Error::Command { .. })),
        "{refused:?}"
    );
    assert!(
        refused
            .err()
            .map(|error| error.to_string())
            .is_some_and(|message| message.starts_with("commande refusée : ")),
        "le message dit d'où vient le refus"
    );
    assert_eq!(
        file_names(&dir)?,
        ["cache", "projet.svarog.lock"],
        "rien n'a été écrit"
    );
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une sauvegarde automatique plus récente que le fichier est ce qu'un
/// plantage a laissé : l'ouverture la signale et ouvre le fichier, pas
/// elle.
#[test]
fn opening_reports_the_autosave_a_crash_left_beside_the_project() -> TestResult {
    let dir = temp_dir("plantage")?;
    let path = dir.join("projet.svarog");
    let mut first = service(&dir)?;
    first.new_project(new_project("Plantage")?, &path)?;
    first.save()?;
    first.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    first.close();
    // Les deux écritures se suivent de trop près pour que l'horloge du
    // système de fichiers les distingue : les dates sont posées.
    set_modified(&path, 1_700_000_000)?;
    set_modified(&dir.join("projet.autosave.svarog"), 1_700_000_060)?;

    let mut second = service(&dir)?;
    let report = second.open(&path, &[])?;
    assert!(report.autosave_available);
    assert!(
        second.editor()?.timeline().tracks().is_empty(),
        "le projet ouvert est celui du fichier"
    );
    second.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le verrou est celui de l'ouverture, pas d'une écriture : pris par le
/// service et rendu par lui, le fichier restant là, vidé (`io/lock.rs`).
#[test]
fn opening_takes_the_project_lock_and_closing_gives_it_back() -> TestResult {
    let dir = temp_dir("verrou")?;
    let path = dir.join("projet.svarog");
    let lock = dir.join("projet.svarog.lock");
    let mut service = service(&dir)?;
    service.new_project(new_project("Verrou")?, &path)?;
    assert!(
        fs::read_to_string(&lock)?.contains("\"pid\""),
        "le fichier de verrou déclare son tenant"
    );

    service.close();
    assert!(
        fs::read_to_string(&lock)?.is_empty(),
        "rendu, le fichier est vidé sans être effacé"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un service ne sert qu'un projet : en ouvrir un second sans fermer le
/// premier lâcherait son verrou et perdrait ce qui n'a pas été
/// sauvegardé.
#[test]
fn a_second_project_is_refused_while_the_first_is_open() -> TestResult {
    let dir = temp_dir("second")?;
    let first = dir.join("premier.svarog");
    let mut service = service(&dir)?;
    service.new_project(new_project("Premier")?, &first)?;

    let refused = service.new_project(new_project("Second")?, &dir.join("second.svarog"));
    assert!(
        matches!(&refused, Err(Error::AlreadyOpen { path }) if *path == first),
        "{refused:?}"
    );
    assert!(
        !dir.join("second.svarog.lock").exists(),
        "le second n'a même pas été réservé"
    );

    service.close();
    service.new_project(new_project("Second")?, &dir.join("second.svarog"))?;
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

#[test]
fn a_service_without_a_project_has_nothing_to_save_read_or_edit() -> TestResult {
    let dir = temp_dir("sans-projet")?;
    let mut service = service(&dir)?;
    assert!(matches!(service.save(), Err(Error::NoProject)));
    assert!(matches!(service.editor(), Err(Error::NoProject)));
    assert!(matches!(service.path(), Err(Error::NoProject)));
    assert!(matches!(
        service.command(Editor::undo),
        Err(Error::NoProject)
    ));
    assert_eq!(
        service.media().index().iter().len(),
        0,
        "aucun média n'est servi"
    );
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le fichier ouvert se lit tel que l'ouverture l'a reçu — c'est à côté de
/// lui qu'un appelant range ce qui doit voyager avec le projet —, et plus
/// du tout une fois le projet fermé.
#[test]
fn the_open_project_names_the_file_it_was_opened_from() -> TestResult {
    let dir = temp_dir("chemin")?;
    let created = dir.join("cree.svarog");
    let mut service = service(&dir)?;
    service.new_project(new_project("Créé")?, &created)?;
    assert_eq!(service.path()?, created.as_path());
    service.save()?;
    service.close();
    assert!(matches!(service.path(), Err(Error::NoProject)));

    service.open(&created, &[])?;
    assert_eq!(service.path()?, created.as_path());
    service.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Les noms des fichiers et dossiers du dossier, triés.
fn file_names(dir: &Path) -> Result<Vec<String>, Box<dyn std::error::Error>> {
    let mut names: Vec<String> = fs::read_dir(dir)?
        .map(|entry| Ok(entry?.file_name().to_string_lossy().into_owned()))
        .collect::<std::io::Result<_>>()?;
    names.sort();
    Ok(names)
}

/// Un projet repris par sa **sauvegarde automatique** garde son index de
/// pistes et perd le chemin de leurs textes : le répertoire frère se dérive
/// du fichier ouvert, et `projet.autosave.svarog` n'a jamais eu le sien.
///
/// Ce test **mesure le piège**, il ne le corrige pas : retrancher l'infixe
/// `autosave` ferait partager un même répertoire frère à deux projets
/// distincts, et une attache en écraserait une autre en silence. Le choix
/// est écrit dans `crates/project/src/subtitles.rs` et ticketé (SV-278).
///
/// La mutation qu'il tue dans les deux sens : que `subtitle_srt` cesse de
/// dériver du chemin ouvert — l'assertion d'échec tomberait —, ou que
/// `ProjectParts` cesse de porter `subtitles` — l'index serait vide et
/// `subtitle_srt` rendrait `None` au lieu d'un refus de lecture.
#[test]
fn a_project_resumed_from_its_autosave_keeps_the_index_and_loses_the_text() -> TestResult {
    let dir = temp_dir("sous-titres-autosave")?;
    let path = dir.join("projet.svarog");
    let autosave = dir.join("projet.autosave.svarog");
    let mut first = service(&dir)?;
    first.new_project(new_project("Sous-titres")?, &path)?;
    let tag = LanguageTag::parse("fr")?;
    first.attach_subtitles(
        tag.clone(),
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
        HAND_WRITTEN,
    )?;
    // Attacher n'est pas une commande de montage : c'est celle-ci qui
    // déclenche `Autosave::record`, et donc l'écriture de l'index.
    first.command(|editor| editor.add_track(TrackKind::Video, "V1"))?;
    first.close();

    let kept = load(&autosave, &[], &Anywhere)?.project;
    assert_eq!(
        kept.subtitles.get(&tag),
        Some(&SubtitleTrack {
            mode: SubtitleMode::Sidecar
        }),
        "la sauvegarde automatique porte l'index des pistes"
    );

    let mut second = service(&dir)?;
    second.open(&autosave, &[])?;
    let refused = second.subtitle_srt(&tag);
    assert!(
        matches!(refused, Err(Error::Unreadable { .. })),
        "{refused:?} : le texte est resté sous projet.svarog.d/, \
         et le frère de projet.autosave.svarog n'a jamais existé"
    );
    assert!(
        !srt_path(&autosave, "fr").exists() && srt_path(&path, "fr").is_file(),
        "le texte n'a pas bougé ; c'est le chemin dérivé qui a changé"
    );
    second.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
