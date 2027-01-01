//! Ce que la réponse porte quand le parcours passe, et ce que le refus
//! porte quand il tombe après coup.
//!
//! Hors session, sur un [`Editor`] bâti à la main, pour une raison que les
//! tests de session ne peuvent pas lever : aucune session sans ffmpeg ne
//! produit de timeline de durée non nulle — `add_track` et `remove_track`
//! sont les deux seules opérations qui n'exigent aucun média, et ni l'une
//! ni l'autre ne change la durée. Une assertion de durée jouée là-bas
//! attendrait `"0/1"`, qui est la durée de tous les états atteignables : une
//! constante, non une mesure. Ici la timeline de référence en porte cinq
//! secondes, et l'écriture défaite en ajoute sept.
//!
//! Le refus, lui, ne se joint pas non plus en session : il demande que la
//! sauvegarde automatique échoue *après* que les pas ont été défaits. La
//! fonction qui l'habille s'éprouve donc seule.

use std::num::NonZeroUsize;

use svarog_timeline::{Clip, Editor, Ratio, TimeRange, Timecode, TrackKind, fixtures};

use crate::error::tool_error;

use super::super::{Walked, Way, partial, report, step_names};
use super::*;

/// Profondeur d'historique : plus que ce qu'aucun de ces tests n'écrit.
const DEPTH: usize = 64;

/// Un éditeur sur la timeline de référence — une piste, deux clips, cinq
/// secondes —, sans rien à défaire.
fn editing() -> Result<Editor, Box<dyn std::error::Error>> {
    let depth = NonZeroUsize::new(DEPTH).ok_or("profondeur nulle")?;
    Ok(Editor::new(fixtures::simple_cut()?, depth))
}

/// Un clip de deux secondes posé à dix secondes : la timeline en fait
/// douze, là où elle en faisait cinq.
fn lengthen(editor: &mut Editor) -> Result<(), Box<dyn std::error::Error>> {
    let track = editor.add_track(TrackKind::Video, "V2")?;
    let clip = Clip {
        id: editor.fresh()?,
        media: editor.fresh()?,
        source: TimeRange::new(Timecode::new(0, 1)?, Timecode::new(2, 1)?)?,
        position: Timecode::new(10, 1)?,
        speed: Ratio::default(),
        enabled: true,
        volume: svarog_timeline::Volume::UNITY,
        fade_in: svarog_timeline::Timecode::ZERO,
        fade_out: svarog_timeline::Timecode::ZERO,
        pan: svarog_timeline::Pan::CENTER,
        effects: svarog_timeline::ClipEffects::NEUTRAL,
        transform: svarog_timeline::Transform::IDENTITY,
        color: svarog_timeline::ColorGrade::NEUTRAL,
        motion: svarog_timeline::Motion::STILL,
        video_effects: svarog_timeline::VideoEffects::NEUTRAL,
        reverse: false,
        freeze: false,
        extension_effects: Vec::new(),
        stabilization: svarog_timeline::Stabilization::OFF,
    };
    Ok(editor.add_clip(track, clip)?)
}

/// La durée rendue est celle que le parcours laisse, non celle dont il
/// part, ni une constante.
#[test]
fn the_duration_is_the_one_the_walk_leaves_behind() -> TestResult {
    let mut editor = editing()?;
    let opened = editor.timeline().duration();
    lengthen(&mut editor)?;
    assert_ne!(editor.timeline().duration(), opened, "l'écriture a allongé");

    let mut walked = Walked::default();
    step_names(&mut editor, 1, Way::Undo, &mut walked)?;
    let response = report::report(&report::State::new(&editor), &walked.names, "undone");
    // Cinq secondes : la durée de la timeline de référence, écrite à la
    // main. Douze dirait la durée d'avant le parcours, zéro une constante.
    assert_eq!(response["duration"], json!("5/1"), "{response}");
    assert_eq!(
        response["duration_display"],
        json!("00:00:05.000"),
        "{response}"
    );
    assert_eq!(response["undone"], json!(["add_clip"]), "{response}");
    assert_eq!(response["history_position"], json!(1), "{response}");
    assert_eq!(response["redo_position"], json!(1), "{response}");
    Ok(())
}

/// Un refus tombé sur un parcours entamé nomme ce qui a déjà été défait :
/// c'est le seul endroit où l'agent le lise.
#[test]
fn a_refusal_names_what_the_walk_had_already_done() {
    let refused = partial(
        tool_error("unwritable", "projet.svarog : écriture impossible"),
        &["remove_track", "add_track"],
    );
    assert_eq!(refused.code, "unwritable");
    assert_eq!(
        refused.details,
        Some(json!({ "walked": ["remove_track", "add_track"] })),
        "{refused:?}"
    );
}

/// Les détails que le refus portait déjà restent : le refus du domaine
/// arrive niché sous `source`, et l'écraser rendrait le parcours au prix
/// de la cause.
#[test]
fn what_the_refusal_already_named_survives_the_walk_being_added() {
    let nested = tool_error("command", "opération refusée")
        .with_details(json!({ "source": { "code": "unknown_track" } }));
    let refused = partial(nested, &["lift"]);
    assert_eq!(
        refused.details,
        Some(json!({
            "source": { "code": "unknown_track" },
            "walked": ["lift"],
        })),
        "{refused:?}"
    );
}

/// Un refus tombé au premier pas porte une liste vide, non l'absence du
/// champ : l'agent lit la même forme dans les deux cas.
#[test]
fn a_refusal_before_any_step_carries_an_empty_walk() {
    let refused = partial(tool_error("json", "projet illisible"), &[]);
    assert_eq!(
        refused.details,
        Some(json!({ "walked": [] })),
        "{refused:?}"
    );
}
