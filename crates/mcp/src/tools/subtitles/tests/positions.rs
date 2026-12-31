//! Les hauteurs posées à la main (SV-486) : `style.positions` attaché,
//! relu tel quel, et refusé hors de ses bornes.

use super::*;

/// Une attache incrustée de `OTHER` sous le style `positions` donné.
async fn placed(session: &mut Session, positions: Value) -> Result<Value, Box<dyn StdError>> {
    let style = json!({ "font": "Liberation Sans", "size": 48, "margin": 40,
        "positions": positions });
    session
        .call(
            SET,
            json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": OTHER }),
        )
        .await
}

#[tokio::test]
async fn manual_heights_are_attached_and_read_back_as_written() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = bench(&workspace, &workspace.path().join("p.svarog")).await?;
    let positions = json!([{ "from": "0", "to": "1.5", "y": 45 }]);
    success(&placed(&mut session, positions.clone()).await?)?;
    let read = session.call(GET, json!({ "language": "fr" })).await?;
    session.end().await?;
    assert_eq!(success(&read)?["style"]["positions"], positions);
    Ok(())
}

#[tokio::test]
async fn a_height_outside_the_picture_or_an_empty_passage_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = bench(&workspace, &workspace.path().join("p.svarog")).await?;
    for (positions, code) in [
        (
            json!([{ "from": "0", "to": "1", "y": 101 }]),
            "invalid_params",
        ),
        (json!([{ "from": "2", "to": "1", "y": 50 }]), "invalid_time"),
        (
            json!([{ "from": "-1", "to": "1", "y": 50 }]),
            "invalid_time",
        ),
    ] {
        let result = placed(&mut session, positions.clone()).await?;
        assert_eq!(refusal(&result)?["code"], json!(code), "{positions}");
    }
    session.end().await?;
    Ok(())
}
