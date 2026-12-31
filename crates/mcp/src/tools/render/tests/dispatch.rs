//! Ce que `render_start` remet à la file : la timeline du projet ouvert,
//! le fichier demandé, et la forme de sortie.
//!
//! La raison d'être de l'outil, et la seule chose que sa description
//! promette sans détour. Le moteur d'épreuve inscrit chaque `Launch`
//! (`engine.rs`) : ce qui est affirmé ici est ce que la file a réellement
//! reçu, pas ce que la réponse en dit.

use std::sync::Arc;

use serde_json::json;
use svarog_render::OutputPreset;
use svarog_timeline::{Timecode, TransitionKind};

use crate::testing::{CUT, Session, TestResult, Workspace, with_a_bare_cut};

use super::{
    Fade, Outcome, Received, Script, bench, bench_opening, finished, launched, scripted, start,
    start_with, success, until,
};

/// Ajoute une piste vidéo nommée `name` à la timeline du projet ouvert.
async fn track(session: &mut Session, name: &str) -> TestResult {
    let added = session
        .call(
            "timeline_edit",
            json!({ "op": "add_track", "kind": "video", "name": name }),
        )
        .await?;
    success(&added)?;
    Ok(())
}

/// Les trois presets publiés et les trois chemins demandés arrivent
/// distincts au moteur, avec la timeline du projet ouvert.
///
/// Trois mutations meurent ici, qu'aucun autre test ne voyait : une `job()`
/// qui rendrait une timeline neuve au lieu de l'instantané du projet, un
/// `output()` qui ignorerait `self.output`, et un `Preset::domain()` qui
/// replierait les trois membres sur un seul — seul `youtube_1080p` est
/// jamais demandé ailleurs.
#[tokio::test]
async fn render_start_hands_the_queue_the_output_the_preset_and_the_open_timeline() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    track(&mut session, "Bande maîtresse").await?;
    // Un seul fil : chacun doit finir pour que le suivant atteigne le
    // moteur, et les trois lancements sont alors dans l'ordre demandé.
    script.release(3);
    let asked = [
        ("un.mp4", "youtube_1080p", OutputPreset::YouTube1080p),
        ("deux.mp4", "youtube_2160p", OutputPreset::YouTube2160p),
        ("trois.mov", "prores_proxy", OutputPreset::ProResProxy),
    ];
    let mut last = String::new();
    for (output, preset, _) in &asked {
        last = start_with(&mut session, &workspace, output, preset).await?;
    }
    until(&mut session, &last, "done").await?;
    session.end().await?;

    for (rank, (output, _, preset)) in asked.into_iter().enumerate() {
        let received = script.received(rank)?;
        assert_eq!(
            received,
            Received {
                output: workspace.path().join(output),
                preset,
                tracks: vec!["Bande maîtresse".to_owned()],
                fades: Vec::new(),
                subtitles: None,
                mixdown: svarog_render::Mixdown::default(),
            },
            "rang {rank}"
        );
    }
    Ok(())
}

/// « Le rendu porte la timeline telle qu'elle est à cet instant : l'éditer
/// ensuite ne le change pas », dit la description publiée. Ce que le
/// moteur a reçu ne bouge donc pas quand la timeline bouge — une `job()`
/// qui partagerait la timeline de l'éditeur au lieu d'en prendre
/// l'instantané ferait apparaître la seconde piste ici.
#[tokio::test]
async fn editing_the_timeline_after_a_start_does_not_change_what_the_engine_received() -> TestResult
{
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    track(&mut session, "Avant").await?;
    let id = start(&mut session, &workspace, "figé.mp4").await?;
    // Reçu par le moteur : ce qui suit est bien une édition d'après-coup.
    until(&mut session, &id, "running").await?;
    assert_eq!(launched(&script, 0).await?.tracks, vec!["Avant".to_owned()]);

    track(&mut session, "Après").await?;
    // La timeline de l'éditeur porte bien les deux, elle.
    let read = session.call("timeline_inspect", json!({})).await?;
    let names: Vec<String> = success(&read)?["tracks"]
        .as_array()
        .map(|tracks| {
            tracks
                .iter()
                .filter_map(|track| track["name"].as_str().map(ToOwned::to_owned))
                .collect()
        })
        .unwrap_or_default();
    session.end().await?;

    assert_eq!(
        names,
        vec!["Avant".to_owned(), "Après".to_owned()],
        "{read}"
    );
    assert_eq!(script.received(0)?.tracks, vec!["Avant".to_owned()]);
    Ok(())
}

/// Pose un `dip_to_black` d'une demi-seconde sur la coupe du projet
/// ouvert.
async fn pose_a_fade(session: &mut Session) -> Result<(), Box<dyn std::error::Error>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    let track = success(&read)?["tracks"][0]["track_id"]
        .as_str()
        .ok_or_else(|| format!("piste absente : {read}"))?
        .to_owned();
    let posed = session
        .call(
            "timeline_edit",
            json!({
                "op": "set_transition",
                "track_id": track,
                "at": CUT,
                "kind": "dip_to_black",
                "duration": "1/2",
            }),
        )
        .await?;
    success(&posed)?;
    Ok(())
}

/// Le fondu posé par `timeline_edit` est dans la tâche que `render_start`
/// remet à la file.
///
/// C'est le chaînon que SV-264 ajoute : que le rendu fasse ensuite de ce
/// fondu un mélange sur la coupe est mesuré au pixel, sur un vrai ffmpeg,
/// par `crates/render/tests/transitions.rs`. Ici la seule question est de
/// savoir si l'écriture de l'outil atteint le moteur — une `job()` bâtie
/// sur une timeline neuve rendrait la liste vide, sans que le nom des
/// pistes change.
///
/// La coupe est celle de `testing::with_a_bare_cut`, dont l'entrant lit sa
/// source depuis 1 s : un fondu y est une configuration que le compilateur
/// n'écarte pas d'avance. Sur `fixtures::simple_cut`, dont les deux clips
/// lisent depuis zéro, le seul chaînon outil→moteur du ticket aurait porté
/// un fondu qu'aucun rendu n'aurait accepté. Le moteur est scripté : rien
/// n'est compilé ici, et c'est pourquoi la géométrie mesurée doit être
/// celle qu'un vrai rendu accepterait.
#[tokio::test]
async fn a_fade_posed_by_the_tool_reaches_the_render_job() -> TestResult {
    let workspace = Workspace::new()?;
    let projet = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&projet)?;
    let script = Arc::new(Script::default());
    let mut session = bench_opening(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
        &projet,
    )
    .await?;
    pose_a_fade(&mut session).await?;

    script.release(1);
    let id = start(&mut session, &workspace, "fondu.mp4").await?;
    until(&mut session, &id, "done").await?;
    session.end().await?;

    assert_eq!(
        script.received(0)?.fades,
        vec![Fade {
            track: "V1".to_owned(),
            at: Timecode::new(2, 1)?,
            kind: TransitionKind::DipToBlack,
            duration: Timecode::new(1, 2)?,
        }]
    );
    Ok(())
}
