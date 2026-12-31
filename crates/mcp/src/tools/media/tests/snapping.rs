//! `snap` (SV-452) par le protocole : des positions de `timeline_edit` et
//! de `text_layer_edit` posées sur les temps de clics à 120 BPM générés.
//!
//! Les clics tombent à 0,25 s + 0,5 s·k de leur source ; la musique en
//! joue la part qui commence à 0,25 s, posée au début de la piste : ses
//! temps tombent à 0,5 s·k sur la piste, ses mesures à 2 s·k.

use super::beating::clicks;
use super::*;

/// Une session sur un projet à 25 i/s, une piste « Musique » qui joue les
/// clics depuis 0,25 s, `duration` s'il est donné, une piste « Voix » et
/// une piste de titres ; `None` sur un poste sans ffmpeg.
async fn scored(
    workspace: &Workspace,
    duration: Option<&str>,
) -> Result<Option<(Session, PathBuf)>, Box<dyn StdError>> {
    let Some(media) = clicks(workspace.path())? else {
        return Ok(None);
    };
    let mut session = session(workspace)?;
    let params = json!({
        "path": workspace.path().join("projet.svarog").to_string_lossy(),
        "name": "Aimant",
        "frame_rate": "25/1",
        "resolution": { "width": 1080, "height": 1920 },
        "tracks": [
            { "kind": "audio", "name": "Musique" },
            { "kind": "audio", "name": "Voix" },
            { "kind": "text", "name": "Titres" },
        ],
    });
    success(&session.call("project_new", params).await?)?;
    let mut source = json!({ "path": media.to_string_lossy(), "start": "0.25" });
    if let Some(duration) = duration {
        source["duration"] = json!(duration);
    }
    let music = json!({ "op": "overwrite", "track": "Musique", "at": "0", "source": source });
    success(&session.call("timeline_edit", music).await?)?;
    Ok(Some((session, media)))
}

/// LE CRITÈRE : une coupe demandée à 1,93 s, aimantée au temps, tombe à
/// 2 s, et la réponse dit qu'elle a bougé de 0,07 s.
#[tokio::test]
async fn a_cut_at_1_93_snapped_to_the_beat_falls_on_2() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, _)) = scored(&workspace, None).await? else {
        return Ok(());
    };
    let cut = json!({ "op": "split", "track": "Musique", "at": "1.93", "snap": "beat" });
    let result = session.call("timeline_edit", cut).await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let snapped = &success(&result)?["snapped"];
    assert_eq!(
        snapped,
        &json!([{ "to": "beat", "at": "2", "moved": "0.07" }]),
        "{result}"
    );
    let second = &success(&read)?["clips"][1]["position"];
    assert_eq!(second, &json!("2/1"), "{read}");
    Ok(())
}

/// LE CRITÈRE : au-delà d'une demi-période du dernier temps joué, rien
/// ne bouge, et la réponse le dit.
#[tokio::test]
async fn a_position_past_half_a_period_stays_and_the_answer_says_so() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, media)) = scored(&workspace, Some("3")).await? else {
        return Ok(());
    };
    let source = json!({ "path": media.to_string_lossy(), "duration": "1" });
    let voice = json!({
        "op": "overwrite", "track": "Voix", "at": "6", "source": source, "snap": "beat",
    });
    let result = session.call("timeline_edit", voice).await?;
    session.end().await?;
    let snapped = &success(&result)?["snapped"][0];
    assert_eq!(snapped["at"], json!("6"), "{result}");
    assert_eq!(snapped["moved"], json!("0"), "{result}");
    assert!(snapped["missed"].is_string(), "{result}");
    Ok(())
}

/// Une piste guide (SV-485) passe avant la musique : ses clics, joués
/// depuis 0,13 s de leur source, tombent à 0,12 s + 0,5 s·k sur la piste,
/// et la coupe demandée à 1,93 s va à 2,12 s, et non au temps de 2 s de
/// la musique.
#[tokio::test]
async fn a_cut_snapped_to_the_beat_follows_the_guide_track_first() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, media)) = scored(&workspace, None).await? else {
        return Ok(());
    };
    let source = json!({ "path": media.to_string_lossy(), "start": "0.13" });
    for op in [
        json!({ "op": "add_track", "kind": "audio", "name": "Son tendance" }),
        json!({ "op": "overwrite", "track": "Son tendance", "at": "0", "source": source }),
        json!({ "op": "set_track", "track": "Son tendance", "guide": true }),
    ] {
        success(&session.call("timeline_edit", op).await?)?;
    }
    let cut = json!({ "op": "split", "track": "Musique", "at": "1.93", "snap": "beat" });
    let result = session.call("timeline_edit", cut).await?;
    session.end().await?;
    assert_eq!(
        success(&result)?["snapped"],
        json!([{ "to": "beat", "at": "2.12", "moved": "0.19" }]),
        "{result}"
    );
    Ok(())
}

/// Un titre créé à 1,93 s, aimanté au temps, commence à 2 s et garde sa
/// durée.
#[tokio::test]
async fn a_title_snapped_to_the_beat_starts_on_it_and_keeps_its_duration() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, _)) = scored(&workspace, None).await? else {
        return Ok(());
    };
    let title = json!({
        "op": "create", "track": "Titres", "content": "Pop",
        "range": { "start": "1.93", "duration": "1" },
        "style": {
            "font_family": "DejaVu Sans", "size_px": 48, "color": "#ffffffff", "align": "center",
        },
        "snap": "beat",
    });
    let result = session.call("text_layer_edit", title).await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    assert_eq!(
        success(&result)?["snapped"][0]["at"],
        json!("2"),
        "{result}"
    );
    let range = &success(&read)?["layers"][0]["range"];
    assert_eq!(range["start"], json!("2/1"), "{read}");
    assert_eq!(range["duration"], json!("1/1"), "{read}");
    Ok(())
}

/// Dans un lot, une coupe aimantée à la mesure tombe sur un début de
/// mesure, et son entrée porte son rang.
#[tokio::test]
async fn a_cut_in_a_batch_snapped_to_the_bar_falls_on_a_bar() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, media)) = scored(&workspace, None).await? else {
        return Ok(());
    };
    let source = json!({ "path": media.to_string_lossy(), "duration": "1" });
    let ops = json!([
        { "op": "overwrite", "track": "Voix", "at": "0", "source": source },
        { "op": "split", "track": "Musique", "at": "3.3", "snap": "bar" },
    ]);
    let result = session
        .call("timeline_edit", json!({ "op": "batch", "ops": ops }))
        .await?;
    session.end().await?;
    assert_eq!(
        success(&result)?["snapped"],
        json!([{ "to": "bar", "at": "4", "moved": "0.7", "index": 1 }]),
        "{result}"
    );
    Ok(())
}

/// `snap: "frame"` (SV-474) sur une pose : sa position et le début et la
/// durée de sa source arrondis à la trame la plus proche, l'écart le plus
/// grand rendu.
///
/// Tue : la source gardée hors trame (le domaine la refuserait), ou
/// l'écart de la position rendu au lieu du plus grand.
#[tokio::test]
async fn a_clip_snapped_to_the_frame_rounds_its_position_and_source() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, media)) = scored(&workspace, None).await? else {
        return Ok(());
    };
    let source = json!({ "path": media.to_string_lossy(), "start": "0.25", "duration": "1.015" });
    let voice = json!({ "op": "overwrite", "track": "Voix", "at": "3.03", "source": source, "snap": "frame" });
    let result = session.call("timeline_edit", voice).await?;
    let read = session.call("timeline_inspect", json!({})).await?;
    session.end().await?;
    let snapped = &success(&result)?["snapped"];
    assert_eq!(
        snapped,
        &json!([{ "to": "frame", "max_offset": "0.015" }]),
        "{result}"
    );
    let clips = success(&read)?["clips"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    let laid = clips.iter().find(|clip| clip["position"] == json!("76/25"));
    let laid = laid.ok_or_else(|| format!("clip absent de 3,04 s : {read}"))?;
    assert_eq!(laid["source"]["start"], json!("6/25"), "{laid}");
    assert_eq!(laid["source"]["duration"], json!("1/1"), "{laid}");
    Ok(())
}
