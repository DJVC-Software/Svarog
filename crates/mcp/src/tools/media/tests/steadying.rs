//! La stabilisation d'un clip par le protocole (SV-522) : `set_clip
//! {stabilization}` lance l'analyse en arrière-plan, `media_list` dit où
//! elle en est, `{"cancel": true}` l'arrête sans rien écrire, un réglage
//! la relance, et l'export refuse d'attendre ou de rendre sans elle.
//!
//! L'analyse passe par un analyseur simulé, qui n'en finit jamais : les
//! épreuves n'attendent aucun ffmpeg pour analyser. Elles importent un
//! vrai média, et rendent `Ok(())` sans ffmpeg.

use std::sync::Arc;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::Duration;

use svarog_render::Detect;

use super::*;
use crate::recipes::{Progress, Running};
use crate::steady::Steadier;
use crate::testing::Counted;

/// Un analyseur qui compte ses lancements, dit la moitié faite, et n'en
/// finit jamais.
#[derive(Default)]
struct Endless {
    runs: AtomicUsize,
}

impl Steadier for Endless {
    fn detects(&self) -> bool {
        true
    }

    fn analyze(&self, _detect: Detect, progress: Progress) -> Running {
        self.runs.fetch_add(1, Ordering::SeqCst);
        Box::pin(async move {
            progress(0.5);
            tokio::time::sleep(Duration::from_secs(600)).await;
            Ok(())
        })
    }
}

/// Une session sur un projet à une piste vidéo, le média posé dessus, son
/// serveur analysant par `steady` ; et l'identifiant du clip.
async fn placed(
    workspace: &Workspace,
    steady: Option<Arc<dyn Steadier>>,
    media: &Path,
) -> Result<(Session, String), Box<dyn StdError>> {
    let server = match steady {
        Some(steady) => {
            let engine = Counted::new(Duration::ZERO).steadied(steady);
            testing::server_with(workspace.path(), engine)?
        }
        // Sans analyseur nommé, celui d'un poste sans libvidstab : le ffmpeg
        // du poste n'en décide pas, et celui d'Ubuntu l'a (SV-533).
        None => testing::server_with(workspace.path(), Counted::new(Duration::ZERO).engine())?,
    };
    let mut session = Session::serve(server);
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Stabilisation", "frame_rate": "25/1",
        "resolution": { "width": 1280, "height": 720 },
        "tracks": [{ "kind": "video", "name": "Vidéo" }],
    });
    success(&session.call("project_new", params).await?)?;
    let source = json!({ "path": media.to_string_lossy() });
    let op = json!({ "op": "overwrite", "track": "Vidéo", "at": "0", "source": source });
    let done = success(&session.call("timeline_edit", op).await?)?.clone();
    let clip = done["created_clip_ids"][0].as_str().ok_or("clip absent")?;
    Ok((session, clip.to_owned()))
}

/// `set_clip {stabilization}` sur `clip`.
fn steadied(clip: &str, stabilization: &Value) -> Value {
    json!({ "op": "set_clip", "clip_id": clip, "stabilization": stabilization })
}

/// L'analyse que `media_list` dit du seul média, une fois dans l'état
/// `state`, dans les dix secondes.
async fn analysis(session: &mut Session, state: &str) -> Result<Value, Box<dyn StdError>> {
    let mut last = Value::Null;
    for _ in 0..600 {
        let listed = session.call("media_list", json!({})).await?;
        last = success(&listed)?["media"].clone();
        let line = last[0]["stabilization"][0].clone();
        if line["state"] == json!(state) {
            return Ok(line);
        }
        tokio::time::sleep(Duration::from_millis(50)).await;
    }
    // Ce qui a été vu en dernier dit pourquoi, sur un runner qu'on ne
    // rejoue pas (SV-537).
    Err(format!("aucune analyse {state} ; vu en dernier : {last}").into())
}

/// LE CRITÈRE : un clip stabilisé lance l'analyse de son média, dont
/// `media_list` dit la force et la part faite ; l'export refuse
/// d'attendre, le clip nommé.
#[tokio::test]
async fn a_stabilized_clip_is_analyzed_in_the_background_and_export_waits() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let endless = Arc::new(Endless::default());
    let steady = Arc::clone(&endless) as Arc<dyn Steadier>;
    let (mut session, clip) = placed(&workspace, Some(steady), &media).await?;
    let on = json!({ "enabled": true, "shakiness": 7 });
    success(&session.call("timeline_edit", steadied(&clip, &on)).await?)?;
    let line = analysis(&mut session, "analyzing").await?;
    let output = workspace.path().join("sortie.mp4");
    let render = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    let started = session.call("render_start", render).await?;
    session.end().await?;
    assert_eq!(line["shakiness"], json!(7), "{line}");
    assert_eq!(line["progress"], json!(0.5), "{line}");
    assert_eq!(endless.runs.load(Ordering::SeqCst), 1);
    let refused = refusal(&started)?;
    assert_eq!(refused["code"], json!("stabilization_pending"), "{refused}");
    assert_eq!(refused["details"]["clip_ids"], json!([clip]));
    Ok(())
}

/// LE CRITÈRE : « Annuler » arrête l'analyse sans écrire à l'historique,
/// et un réglage de la stabilisation la relance.
#[tokio::test]
async fn a_cancelled_analysis_stays_cancelled_until_a_setting_restarts_it() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let endless = Arc::new(Endless::default());
    let steady = Arc::clone(&endless) as Arc<dyn Steadier>;
    let (mut session, clip) = placed(&workspace, Some(steady), &media).await?;
    let on = json!({ "enabled": true });
    let set = session.call("timeline_edit", steadied(&clip, &on)).await?;
    let rank = success(&set)?["history_position"]
        .as_u64()
        .ok_or("rang absent")?;
    analysis(&mut session, "analyzing").await?;
    let cancel = json!({ "cancel": true });
    let answer = session
        .call("timeline_edit", steadied(&clip, &cancel))
        .await?;
    let cancelled = analysis(&mut session, "cancelled").await?;
    // Rien d'écrit : défaire défait la stabilisation posée, puis la refaire.
    let undone = session.call("timeline_undo", json!({})).await?;
    success(&session.call("timeline_redo", json!({})).await?)?;
    let smoother = json!({ "smoothing": 30 });
    success(
        &session
            .call("timeline_edit", steadied(&clip, &smoother))
            .await?,
    )?;
    analysis(&mut session, "analyzing").await?;
    session.end().await?;
    assert_eq!(success(&answer)?["cancelled"], json!(true), "{answer}");
    assert_eq!(cancelled["reason"], json!("analyse annulée"));
    // Défaire défait la stabilisation : l'annulation n'a rien écrit.
    assert_eq!(
        success(&undone)?["history_position"],
        json!(rank - 1),
        "{undone}"
    );
    assert_eq!(endless.runs.load(Ordering::SeqCst), 2);
    Ok(())
}

/// LE CRITÈRE : sans libvidstab — ici sans ffmpeg pour le moteur —,
/// l'analyse se dit impossible et l'export refuse en clair, sans attendre.
#[tokio::test]
async fn without_libvidstab_the_analysis_is_unavailable_and_export_says_so() -> TestResult {
    let Some(media) = fixture("testsrc-720p-noaudio-5s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let (mut session, clip) = placed(&workspace, None, &media).await?;
    let on = json!({ "enabled": true });
    success(&session.call("timeline_edit", steadied(&clip, &on)).await?)?;
    let line = analysis(&mut session, "unavailable").await?;
    let output = workspace.path().join("sortie.mp4");
    let render = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    let started = session.call("render_start", render).await?;
    session.end().await?;
    let reason = line["reason"].as_str().unwrap_or_default();
    assert!(reason.contains("libvidstab"), "{line}");
    let refused = refusal(&started)?;
    assert_eq!(
        refused["code"],
        json!("stabilization_unavailable"),
        "{refused}"
    );
    Ok(())
}
