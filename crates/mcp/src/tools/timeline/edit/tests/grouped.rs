//! Un geste, une annulation (SV-274) : couper quatre pistes à la tête de
//! lecture d'un seul appel, puis le défaire d'un seul retour, par le
//! protocole, sur une vraie session.
//!
//! Le projet est écrit sur le disque (`testing::written`), sans média
//! importé, donc sans ffmpeg : quatre pistes, dans l'ordre d'empilement
//! « V1 », « A1 », « V2 », « A2 », chacune portant un clip de 5 s en
//! `[0, 5)`, sauf « V2 », coupée en 2 s sous un fondu d'une demi-seconde.
//! Chaque attendu est un littéral, ou ce que `timeline_inspect` a lu avant
//! l'écriture ; jamais ce que l'outil applique.

use std::error::Error as StdError;
use std::num::NonZeroU32;

use serde_json::{Value, json};
use svarog_timeline::{
    Clip, FrameRate, Ratio, TimeRange, Timecode, Timeline, TimelineSettings, TrackId, TrackKind,
    Transition, TransitionKind,
};

use crate::testing::{self, Session, TestResult, Workspace};

use super::super::EDIT;

/// `n` secondes.
fn seconds(n: i64) -> Result<Timecode, Box<dyn StdError>> {
    Ok(Timecode::new(n, 1)?)
}

/// Un clip de `duration` secondes posé en `at` sur `track`, d'un média à
/// lui, sa source lue depuis une seconde : de quoi fondre à son entrée.
fn place(
    timeline: &mut Timeline,
    track: TrackId,
    at: i64,
    duration: i64,
) -> Result<(), Box<dyn StdError>> {
    let clip = Clip {
        id: timeline.fresh()?,
        media: timeline.fresh()?,
        source: TimeRange::new(seconds(1)?, seconds(duration)?)?,
        position: seconds(at)?,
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
    Ok(timeline.add_clip(track, clip)?)
}

/// Les quatre pistes de l'en-tête.
fn four_tracks() -> Result<Timeline, Box<dyn StdError>> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, (1_920, 1_080))?;
    let mut timeline = Timeline::new(settings);
    let names = [
        (TrackKind::Video, "V1"),
        (TrackKind::Audio, "A1"),
        (TrackKind::Video, "V2"),
        (TrackKind::Audio, "A2"),
    ];
    for (kind, name) in names {
        let track = timeline.add_track(kind, name)?;
        if name == "V2" {
            place(&mut timeline, track, 0, 2)?;
            place(&mut timeline, track, 2, 3)?;
            let fade = Transition {
                kind: TransitionKind::CrossFade,
                duration: Timecode::new(1, 2)?,
            };
            timeline
                .track_mut(track)
                .ok_or("piste V2 absente")?
                .set_transition(seconds(2)?, fade)?;
        } else {
            place(&mut timeline, track, 0, 5)?;
        }
    }
    timeline.check_invariants()?;
    Ok(timeline)
}

/// Une session sur le projet des quatre pistes, ouvert, et le serveur
/// qu'une seconde session partagerait.
async fn opened(
    workspace: &Workspace,
) -> Result<(crate::server::SvarogServer, Session), Box<dyn StdError>> {
    let path = workspace.path().join("quatre.svarog");
    testing::written(&path, "Quatre pistes", four_tracks()?)?;
    let server = testing::server(workspace.path())?;
    let mut session = Session::serve(server.clone());
    let open = json!({ "path": path.to_string_lossy() });
    done(&mut session, "project_open", open).await?;
    Ok((server, session))
}

/// Le contenu structuré d'un appel qui aboutit ; une erreur sinon.
async fn done(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] == json!(true) {
        return Err(format!("{tool} refusé : {result}").into());
    }
    Ok(result["structuredContent"].clone())
}

/// Le refus d'un appel ; une erreur s'il aboutit.
async fn refusal(
    session: &mut Session,
    tool: &str,
    arguments: Value,
) -> Result<Value, Box<dyn StdError>> {
    let result = session.call(tool, arguments).await?;
    if result["isError"] != json!(true) {
        return Err(format!("{tool} accepté : {result}").into());
    }
    Ok(result["structuredContent"].clone())
}

/// La page entière que `session` lit.
async fn inspect(session: &mut Session) -> Result<Value, Box<dyn StdError>> {
    done(session, "timeline_inspect", json!({})).await
}

/// Combien de clips la page porte sur la piste de rang `rank`.
fn clips_on(page: &Value, rank: usize) -> usize {
    let track = &page["tracks"][rank]["track_id"];
    page["clips"].as_array().map_or(0, |clips| {
        clips
            .iter()
            .filter(|clip| clip["track_id"] == *track)
            .count()
    })
}

/// Le critère : quatre pistes coupées en 1 s d'un seul `split_all`, puis
/// un seul `timeline_undo`. Les quatre coupes disparaissent, le rang recule
/// d'un et non de quatre, et `undone` porte un seul nom, celui de l'op.
///
/// Tue : un geste qui pousserait un pas par coupe ; un retour qui n'en
/// déferait qu'une ; une étiquette autre que `split_all`.
#[tokio::test]
async fn four_tracks_cut_at_the_playhead_come_back_in_one_undo() -> TestResult {
    let workspace = Workspace::new()?;
    let (_, mut session) = opened(&workspace).await?;
    let before = inspect(&mut session).await?;
    let rank = before["history_position"].as_u64().ok_or("rang absent")?;
    let op = "split_all";
    let cut = done(&mut session, EDIT, json!({ "op": op, "at": "1/1" })).await?;
    assert_eq!(cut["history_position"], json!(rank + 1), "{cut}");
    let after = inspect(&mut session).await?;
    for (track, clips) in [(0, 2), (1, 2), (2, 3), (3, 2)] {
        assert_eq!(clips_on(&after, track), clips, "piste {track} : {after}");
    }
    let undo = done(&mut session, "timeline_undo", json!({})).await?;
    assert_eq!(undo["undone"], json!([op]), "{undo}");
    let undone = inspect(&mut session).await?;
    assert_eq!(undone["history_position"], json!(rank), "{undone}");
    assert_eq!(testing::timeline_of(undone)?, testing::timeline_of(before)?);
    session.end().await
}

/// Coupées en 2,4 s, les deux premières pistes le seraient, mais la
/// troisième refuse : sa moitié gauche, de 0,4 s, ne tient pas le fondu
/// d'une demi-seconde posé sur sa coupe en 2 s. Rien n'est écrit : les
/// quatre pistes relues identiques, le rang immobile, et ce qui était à
/// refaire l'est toujours.
///
/// Tue : un geste qui garderait les coupes faites avant le refus ; un
/// refus qui fermerait ce qui pouvait se refaire.
#[tokio::test]
async fn a_refusal_on_the_third_of_four_cuts_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let (_, mut session) = opened(&workspace).await?;
    let video = inspect(&mut session).await?["tracks"][0]["track_id"].clone();
    let renamed = json!({ "op": "set_track", "track_id": video, "name": "Caméra" });
    done(&mut session, EDIT, renamed).await?;
    done(&mut session, "timeline_undo", json!({})).await?;
    let before = inspect(&mut session).await?;
    assert_eq!(before["redo_position"], json!(1), "{before}");
    let cut = json!({ "op": "split_all", "at": "12/5" });
    let refused = refusal(&mut session, EDIT, cut).await?;
    assert_eq!(refused["code"], json!("command"), "{refused}");
    let source = &refused["details"]["source"]["code"];
    assert_eq!(source, &json!("transition_too_long"), "{refused}");
    let after = inspect(&mut session).await?;
    for track in 0..4 {
        assert_eq!(
            clips_on(&after, track),
            clips_on(&before, track),
            "piste {track}"
        );
    }
    assert_eq!(after, before);
    session.end().await
}

/// Un clip de la piste de rang `rank`, tel que la page le nomme.
fn one_on(page: &Value, rank: usize) -> Result<Value, Box<dyn StdError>> {
    let track = &page["tracks"][rank]["track_id"];
    let clips = page["clips"].as_array().ok_or("page sans clips")?;
    let clip = clips.iter().find(|clip| clip["track_id"] == *track);
    Ok(clip.ok_or("piste sans clip")?["id"].clone())
}

/// Un clip de chacune des quatre pistes retiré d'un geste, en refermant
/// puis en laissant les trous : chaque geste est un pas, qu'un seul
/// `timeline_undo` rend entier sous le mot même de son `op`.
///
/// Tue : un retrait par pas ; une étiquette autre que l'`op`.
#[tokio::test]
async fn a_selection_removed_comes_back_in_one_undo_under_its_op() -> TestResult {
    let workspace = Workspace::new()?;
    let (_, mut session) = opened(&workspace).await?;
    let before = inspect(&mut session).await?;
    let rank = before["history_position"].as_u64().ok_or("rang absent")?;
    let mut selection = Vec::new();
    for track in 0..4 {
        selection.push(one_on(&before, track)?);
    }
    for op in ["ripple_delete_clips", "lift_clips"] {
        let removed = json!({ "op": op, "clip_ids": selection });
        let removed = done(&mut session, EDIT, removed).await?;
        assert_eq!(removed["history_position"], json!(rank + 1), "{removed}");
        let undo = done(&mut session, "timeline_undo", json!({})).await?;
        assert_eq!(undo["undone"], json!([op]), "{undo}");
        let undone = inspect(&mut session).await?;
        assert_eq!(undone["history_position"], json!(rank), "{undone}");
        assert_eq!(
            testing::timeline_of(undone)?,
            testing::timeline_of(before.clone())?
        );
    }
    session.end().await
}

/// Le clip de « V1 » et les deux de « V2 » retirés d'un geste, puis « A1 »
/// et « A2 », seules à garder un clip, coupées en 1 s d'un autre ; chacun
/// défait puis refait : `redone` porte le mot de l'`op`, et la timeline
/// relue est celle d'après le geste, identifiants compris.
///
/// Tue : un refait qui ne remettrait que la dernière piste touchée ; un
/// refait joué à rebours, qui rendrait à « V2 » son second clip ; des
/// coupes refaites sous des identifiants neufs.
#[tokio::test]
async fn a_gesture_undone_then_redone_is_written_whole_again() -> TestResult {
    let workspace = Workspace::new()?;
    let (_, mut session) = opened(&workspace).await?;
    let before = inspect(&mut session).await?;
    let clips = before["clips"].as_array().ok_or("page sans clips")?;
    let mut selection = Vec::new();
    for rank in [0, 2] {
        let track = &before["tracks"][rank]["track_id"];
        let on_track = clips.iter().filter(|clip| clip["track_id"] == *track);
        selection.extend(on_track.map(|clip| clip["id"].clone()));
    }
    assert_eq!(selection.len(), 3, "{before}");
    let gestures = [
        json!({ "op": "ripple_delete_clips", "clip_ids": selection }),
        json!({ "op": "split_all", "at": "1/1" }),
    ];
    for gesture in gestures {
        done(&mut session, EDIT, gesture.clone()).await?;
        let after = inspect(&mut session).await?;
        done(&mut session, "timeline_undo", json!({})).await?;
        let redo = done(&mut session, "timeline_redo", json!({})).await?;
        assert_eq!(redo["redone"], json!([gesture["op"]]), "{redo}");
        let redone = inspect(&mut session).await?;
        assert_eq!(testing::timeline_of(redone)?, testing::timeline_of(after)?);
    }
    session.end().await
}

/// L'annulation est globale : la fenêtre, dans sa propre session sur le
/// même serveur, défait d'un retour le geste de l'agent, et l'agent relit
/// la timeline d'avant son geste.
///
/// Tue : un historique tenu par session ; un geste défait coupe par coupe.
#[tokio::test]
async fn the_window_undoes_the_gesture_of_the_agent_in_one_step() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = opened(&workspace).await?;
    let mut window = Session::serve(server);
    let before = inspect(&mut agent).await?;
    done(&mut agent, EDIT, json!({ "op": "split_all", "at": "1/1" })).await?;
    let undo = done(&mut window, "timeline_undo", json!({})).await?;
    assert_eq!(undo["undone"], json!(["split_all"]), "{undo}");
    let undone = inspect(&mut agent).await?;
    assert_eq!(undone["history_position"], before["history_position"]);
    assert_eq!(testing::timeline_of(undone)?, testing::timeline_of(before)?);
    window.end().await?;
    agent.end().await
}
