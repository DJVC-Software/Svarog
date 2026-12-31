//! `media_import` qui pose une transition sur chaque coupe (SV-490) : la
//! suite d'images de 2 s de `cutting.rs`, coupée en trois plans.

use super::cutting::{staged, starts};
use super::*;

/// Les transitions de la timeline : l'instant de leur coupe et leur durée.
async fn faded(session: &mut Session) -> Result<Vec<(Value, Value)>, Box<dyn StdError>> {
    let read = session.call("timeline_inspect", json!({})).await?;
    let transitions = success(&read)?["transitions"]
        .as_array()
        .cloned()
        .unwrap_or_default();
    Ok(transitions
        .iter()
        .map(|fade| (fade["at"].clone(), fade["duration"].clone()))
        .collect())
}

/// LE CRITÈRE : deux coupes, deux transitions de la forme demandée, et
/// un seul `timeline_undo` défait les plans avec elles. Sous `snap`, la
/// transition tombe sur la coupe aimantée.
#[tokio::test]
async fn each_cut_gets_the_default_transition_undone_with_the_import() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, dir)) = staged(&workspace).await? else {
        return Ok(());
    };
    let params = json!({ "path": dir.to_string_lossy(), "frame_rate": "24/1",
        "track": "Vidéo", "cuts": ["1.2", "0.41"], "snap": "frame",
        "default_transition": { "shape": "dissolve", "duration": "1/10" } });
    let result = session.call("media_import", params).await?;
    let laid = faded(&mut session).await?;
    let undone = session.call("timeline_undo", json!({})).await?;
    let (after, clips) = (faded(&mut session).await?, starts(&mut session).await?);
    session.end().await?;
    let answer = success(&result)?;
    assert_eq!(answer["transitions_set"], json!(2), "{answer}");
    assert_eq!(answer["transitions_clamped"], json!([]), "{answer}");
    let wanted = [(json!("2/5"), json!("1/10")), (json!("6/5"), json!("1/10"))];
    assert_eq!(laid, wanted);
    success(&undone)?;
    assert_eq!(after, Vec::new());
    assert_eq!(clips, Vec::<Value>::new());
    Ok(())
}

/// Une durée plus longue que la moitié du plus court des deux plans
/// voisins est ramenée à cette moitié, coupe par coupe, et nommée.
#[tokio::test]
async fn a_transition_longer_than_half_a_shot_is_clamped_to_that_half() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, dir)) = staged(&workspace).await? else {
        return Ok(());
    };
    // Trois plans : 0,4 s, 0,8 s, 0,8 s.
    let params = json!({ "path": dir.to_string_lossy(), "frame_rate": "24/1",
        "track": "Vidéo", "cuts": ["0.4", "1.2"],
        "default_transition": { "shape": "cross_fade", "duration": "1" } });
    let result = session.call("media_import", params).await?;
    let laid = faded(&mut session).await?;
    session.end().await?;
    let answer = success(&result)?;
    let clamped = json!([{ "at": "0.4", "duration": "0.2" }, { "at": "1.2", "duration": "0.4" }]);
    assert_eq!(answer["transitions_clamped"], clamped, "{answer}");
    let wanted = [(json!("2/5"), json!("1/5")), (json!("6/5"), json!("2/5"))];
    assert_eq!(laid, wanted);
    Ok(())
}

/// Une forme inconnue est refusée en `unknown_transition_shape` avec les
/// formes connues ; `default_transition` sans `cuts`, ou d'une durée
/// nulle, en `invalid_params` : rien n'est posé.
#[tokio::test]
async fn a_bad_default_transition_is_refused_with_a_typed_code() -> TestResult {
    let workspace = Workspace::new()?;
    let Some((mut session, dir)) = staged(&workspace).await? else {
        return Ok(());
    };
    let cases = bad_cases(&dir.to_string_lossy());
    let mut refusals = Vec::new();
    for (params, code) in cases {
        let result = session.call("media_import", params).await?;
        refusals.push((refusal(&result)?.clone(), code));
    }
    let laid = starts(&mut session).await?;
    session.end().await?;
    for (refused, code) in &refusals {
        assert_eq!(refused["code"], json!(code), "{refused}");
        assert_eq!(refused["details"]["parameter"], json!("default_transition"));
    }
    let available = &refusals[0].0["details"]["available"];
    assert!(
        available
            .as_array()
            .is_some_and(|all| all.contains(&json!("cross_fade"))),
        "{available}"
    );
    assert_eq!(laid, Vec::<Value>::new());
    Ok(())
}

/// Les trois appels refusés, et le code de chacun.
fn bad_cases(path: &str) -> [(Value, &'static str); 3] {
    let fade = |shape: &str, duration: &str| json!({ "shape": shape, "duration": duration });
    let cut = |default: Value| json!({ "path": path, "track": "Vidéo", "cuts": ["1"], "default_transition": default });
    let uncut =
        json!({ "path": path, "track": "Vidéo", "default_transition": fade("blur", "0.2") });
    [
        (cut(fade("spin", "0.2")), "unknown_transition_shape"),
        (uncut, "invalid_params"),
        (cut(fade("blur", "0")), "invalid_params"),
    ]
}
