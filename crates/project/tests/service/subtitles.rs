//! Les sous-titres du projet ouvert : attachés, relus, sauvegardés,
//! rouverts.
//!
//! Aucun média, donc aucun ffmpeg : ce qui se mesure ici est l'index dans
//! le projet et le texte dans le répertoire frère.

use std::fs;

use svarog_project::{Error, LanguageTag, SubtitleMode, SubtitleTrack};

use crate::{HAND_WRITTEN, TestResult, new_project, service, srt_path, temp_dir};

/// Le texte attaché revient tel quel, et il est dans le répertoire frère,
/// sous la graphie conventionnelle de l'étiquette.
#[test]
fn an_attached_srt_comes_back_byte_for_byte_from_the_sibling_directory() -> TestResult {
    let dir = temp_dir("sous-titres-attache")?;
    let path = dir.join("projet.svarog");
    let mut project = service(&dir)?;
    project.new_project(new_project("Sous-titres")?, &path)?;

    let written = project.attach_subtitles(
        LanguageTag::parse("SR-latn")?,
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
        HAND_WRITTEN,
    )?;
    assert_eq!(written, srt_path(&path, "sr-Latn"));
    assert_eq!(fs::read_to_string(&written)?, HAND_WRITTEN);

    let tag = LanguageTag::parse("sr-Latn")?;
    assert_eq!(
        project.subtitle_srt(&tag)?.as_deref(),
        Some(HAND_WRITTEN),
        "le service ne reformate pas ce qu'on lui a donné"
    );
    assert_eq!(
        project.subtitles(&tag)?,
        Some(&SubtitleTrack {
            mode: SubtitleMode::Sidecar
        })
    );
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Sauvegardé puis rouvert par un **autre** service : l'index est dans le
/// fichier, et le texte à côté. Rien de ce qui est affirmé après la
/// réouverture ne peut venir de la mémoire du premier.
#[test]
fn a_saved_project_still_answers_after_a_reopen_by_another_service() -> TestResult {
    let dir = temp_dir("sous-titres-cycle")?;
    let path = dir.join("projet.svarog");
    let mut first = service(&dir)?;
    first.new_project(new_project("Sous-titres")?, &path)?;
    first.attach_subtitles(
        LanguageTag::parse("fr")?,
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
        HAND_WRITTEN,
    )?;
    first.save()?;
    first.close();

    // Le fichier ne nomme aucun chemin de sous-titres : il nomme la
    // langue, et le chemin se dérive. Un chemin écrit ici serait un second
    // site à borner à l'ouverture (`io/load.rs`).
    let text = fs::read_to_string(&path)?;
    let index = text
        .find("\"subtitles\"")
        .ok_or("pas d'index de sous-titres")?;
    let end = text[index..].find("},").ok_or("index non terminé")?;
    let written = &text[index..index + end];
    assert!(
        !written.contains('/') && !written.contains('\\'),
        "{written} : aucun chemin ne s'écrit dans le fichier"
    );

    let mut second = service(&dir)?;
    second.open(&path, &[])?;
    let tag = LanguageTag::parse("fr")?;
    assert_eq!(second.subtitle_srt(&tag)?.as_deref(), Some(HAND_WRITTEN));
    assert_eq!(second.subtitle_languages()?, vec![&tag]);
    second.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Le texte est relu du disque à chaque appel, jamais gardé à l'attache :
/// une passe de localisation qui réécrit le `.srt` est vue par la
/// relecture suivante.
#[test]
fn the_srt_is_read_from_the_disk_again_at_every_call() -> TestResult {
    let dir = temp_dir("sous-titres-relecture")?;
    let path = dir.join("projet.svarog");
    let mut project = service(&dir)?;
    project.new_project(new_project("Sous-titres")?, &path)?;
    let tag = LanguageTag::parse("fr")?;
    let written = project.attach_subtitles(
        tag.clone(),
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
        HAND_WRITTEN,
    )?;
    fs::write(&written, "1\n00:00:00,000 --> 00:00:01,000\nAutre.\n\n")?;
    assert_eq!(
        project.subtitle_srt(&tag)?.as_deref(),
        Some("1\n00:00:00,000 --> 00:00:01,000\nAutre.\n\n")
    );
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Deux langues restent distinctes ; la même est remplacée, texte et mode.
#[test]
fn two_languages_are_kept_apart_and_the_same_one_is_replaced() -> TestResult {
    let dir = temp_dir("sous-titres-deux")?;
    let path = dir.join("projet.svarog");
    let mut project = service(&dir)?;
    project.new_project(new_project("Sous-titres")?, &path)?;
    let sidecar = || SubtitleTrack {
        mode: SubtitleMode::Sidecar,
    };
    let cue = |text: &str| format!("1\n00:00:00,000 --> 00:00:01,000\n{text}\n\n");
    project.attach_subtitles(LanguageTag::parse("fr")?, sidecar(), &cue("fr"))?;
    project.attach_subtitles(LanguageTag::parse("sr-Latn")?, sidecar(), &cue("sr"))?;
    let fr = LanguageTag::parse("fr")?;
    let sr = LanguageTag::parse("sr-Latn")?;
    assert_eq!(project.subtitle_srt(&fr)?, Some(cue("fr")));
    assert_eq!(project.subtitle_srt(&sr)?, Some(cue("sr")));
    assert_eq!(project.subtitle_languages()?, vec![&fr, &sr]);

    project.attach_subtitles(LanguageTag::parse("fr")?, sidecar(), &cue("fr, encore"))?;
    assert_eq!(project.subtitle_srt(&fr)?, Some(cue("fr, encore")));
    assert_eq!(
        project.subtitle_languages()?,
        vec![&fr, &sr],
        "toujours deux"
    );
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Un texte qui n'est pas du `SubRip` est refusé, et il ne laisse rien
/// derrière lui : ni fichier, ni piste à l'index.
///
/// Sans ce refus, le texte entrerait dans le répertoire frère et c'est le
/// rendu qui échouerait, des minutes plus tard et loin de l'appel fautif.
#[test]
fn a_text_that_is_not_subrip_is_refused_and_writes_nothing() -> TestResult {
    let dir = temp_dir("sous-titres-refus")?;
    let path = dir.join("projet.svarog");
    let mut project = service(&dir)?;
    project.new_project(new_project("Sous-titres")?, &path)?;
    let tag = LanguageTag::parse("fr")?;
    let refused = project.attach_subtitles(
        tag.clone(),
        SubtitleTrack {
            mode: SubtitleMode::Sidecar,
        },
        "1\n00:00:00,000 --> 00:00:01,000\nUn.\n\ndeux\n",
    );
    let Err(Error::InvalidSubtitles { line, reason }) = refused else {
        return Err(format!("{refused:?} : refus attendu").into());
    };
    assert_eq!(line, Some(5), "la ligne du numéro attendu");
    assert_eq!(reason, "numéro de sous-titre attendu");
    assert_eq!(project.subtitles(&tag)?, None, "aucune piste attachée");
    assert!(
        !srt_path(&path, "fr").exists(),
        "aucun fichier laissé derrière"
    );
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}

/// Une langue jamais attachée n'a rien à rendre — ce n'est pas un `.srt`
/// vide —, et sans projet ouvert il n'y a même pas de fichier où chercher.
#[test]
fn an_unattached_language_gives_nothing_and_no_project_refuses() -> TestResult {
    let dir = temp_dir("sous-titres-absents")?;
    let path = dir.join("projet.svarog");
    let mut project = service(&dir)?;
    let tag = LanguageTag::parse("fr")?;
    assert!(matches!(project.subtitles(&tag), Err(Error::NoProject)));
    assert!(matches!(project.subtitle_srt(&tag), Err(Error::NoProject)));
    assert!(matches!(
        project.subtitle_languages(),
        Err(Error::NoProject)
    ));
    assert!(matches!(
        project.attach_subtitles(
            tag.clone(),
            SubtitleTrack {
                mode: SubtitleMode::Sidecar
            },
            "",
        ),
        Err(Error::NoProject)
    ));

    project.new_project(new_project("Sous-titres")?, &path)?;
    assert_eq!(project.subtitles(&tag)?, None);
    assert_eq!(project.subtitle_srt(&tag)?, None);
    assert!(project.subtitle_languages()?.is_empty());
    project.close();
    fs::remove_dir_all(dir)?;
    Ok(())
}
