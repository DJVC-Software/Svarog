//! Une transition d'extension (SV-552) passe par le fichier `.svarog` :
//! `save` puis `load` la relisent telle quelle, sans violation, que le
//! paquet qui l'apporte soit installé ou non — le projet ne garde que sa
//! référence, et c'est le rendu qui la juge.

use std::error::Error as StdError;
use std::fs;

use svarog_project::{Anywhere, Project, ProjectMeta, load, save};
use svarog_timeline::{
    EffectToken, ExtensionTransition, Timecode, Transition, TransitionKind, fixtures,
};

type TestResult = Result<(), Box<dyn StdError>>;

/// Le projet de test, un fondu `fade` posé sur sa coupe `cut`.
fn carrying(cut: Timecode, fade: Transition) -> Result<Project, Box<dyn StdError>> {
    let mut timeline = fixtures::with_transition()?;
    let video = timeline.tracks()[0].id();
    timeline
        .track_mut(video)
        .ok_or("piste absente")?
        .set_transition(cut, fade)?;
    let metadata = ProjectMeta {
        name: "Transition d'extension".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    Ok(Project::new(metadata, timeline))
}

#[test]
fn an_extension_transition_reads_back_identical_after_save() -> TestResult {
    let cut = Timecode::new(2, 1)?;
    let placed = ExtensionTransition {
        extension: EffectToken::new("transitions-plus")?,
        transition: EffectToken::new("diagonale-haut-gauche")?,
    };
    let fade = Transition {
        kind: TransitionKind::Extension(placed),
        duration: Timecode::new(1, 2)?,
    };
    let project = carrying(cut, fade.clone())?;
    let dir = std::env::temp_dir().join(format!("svarog-passage-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let path = dir.join("projet.svarog");
    save(&project, &path)?;
    let written = fs::read_to_string(&path)?;
    for part in [
        r#""extension": "transitions-plus""#,
        r#""transition": "diagonale-haut-gauche""#,
    ] {
        assert!(
            written.contains(part),
            "la référence s'écrit entière : {part}"
        );
    }
    let report = load(&path, &[], &Anywhere)?;
    assert_eq!(report.violations, []);
    let read = report.project.timeline.tracks()[0]
        .transition_at(cut)
        .cloned();
    assert_eq!(read, Some(fade));
    assert_eq!(report.project.to_json()?, project.to_json()?);
    fs::remove_dir_all(dir)?;
    Ok(())
}
