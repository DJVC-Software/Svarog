//! Ce que l'agent lit d'un refus : niché sous `command` pour ce que le
//! domaine juge, à plat pour ce que la frontière juge, `invalid_params`
//! pour ce que le schéma refuse — et, dans les trois cas, rien d'écrit.
//!
//! « Rien d'écrit » se mesure par ce que l'agent peut lire : la page de
//! `timeline_inspect`, identique avant et après les refus, et le rang que
//! rend l'écriture suivante, qui n'a avancé que d'un pas.

use serde_json::{Value, json};

use super::{
    EDIT, TestResult, Workspace, add_track, create_title, inspect, opened, structured, succeeded,
    title_on,
};

/// Le refus de `arguments`, son contenu structuré.
async fn refused(
    session: &mut crate::testing::Session,
    arguments: Value,
) -> Result<Value, Box<dyn std::error::Error>> {
    let named = arguments.to_string();
    let result = session.call(EDIT, arguments).await?;
    assert_eq!(result["isError"], json!(true), "{named} : {result}");
    Ok(structured(&result)?.clone())
}

/// Six appels que le domaine refuse, un par règle, sur la piste texte
/// `text` où le calque `layer` occupe `[0, 2)`, et à côté de la piste
/// vidéo `video`.
fn domain_refusals(text: &str, video: &str, layer: &str) -> Vec<(Value, &'static str)> {
    let mut overlapping = title_on(text);
    overlapping["range"] = json!({ "start": "1/1", "duration": "2/1" });
    let too_long = "x".repeat(2_001);
    let out_of_image = json!({ "x": "1/2", "y": "3/2" });
    vec![
        (title_on(video), "wrong_track_kind"),
        (overlapping, "layer_overlap"),
        (
            json!({ "op": "update", "layer_id": "9999", "content": "Rien" }),
            "unknown_layer",
        ),
        (
            json!({ "op": "delete", "layer_id": "9999" }),
            "unknown_layer",
        ),
        (
            json!({ "op": "update", "layer_id": layer, "content": too_long }),
            "text_too_long",
        ),
        (
            json!({ "op": "update", "layer_id": layer, "position": out_of_image }),
            "position_out_of_image",
        ),
    ]
}

#[tokio::test]
async fn a_refusal_of_the_domain_is_nested_under_command_and_writes_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let text = add_track(&mut session, "text", "Titres").await?;
    let video = add_track(&mut session, "video", "V1").await?;
    let layer = create_title(&mut session, &text).await?;
    let before = inspect(&mut session).await?;

    for (arguments, code) in domain_refusals(&text, &video, &layer) {
        let named = arguments.to_string();
        let body = refused(&mut session, arguments).await?;
        assert_eq!(body["code"], json!("command"), "{named} : {body}");
        assert_eq!(
            body["details"]["source"]["code"],
            json!(code),
            "{named} : {body}"
        );
    }

    assert_eq!(inspect(&mut session).await?, before);
    // Deux pistes et un calque : trois pas. Le retrait est le quatrième, et
    // aucun des six refus ne s'est glissé entre eux.
    let deleted = succeeded(
        &mut session,
        EDIT,
        json!({ "op": "delete", "layer_id": layer }),
    )
    .await?;
    assert_eq!(deleted["history_position"], json!(4), "{deleted}");
    session.end().await?;
    Ok(())
}

/// Les refus de forme sont jugés avant la commande : ils sortent à plat,
/// sans `source`.
#[tokio::test]
async fn a_malformed_value_is_refused_flat_before_the_command() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let text = add_track(&mut session, "text", "Titres").await?;
    let layer = create_title(&mut session, &text).await?;
    let before = inspect(&mut session).await?;

    let mut badly_timed = title_on(&text);
    badly_timed["range"]["start"] = json!("00:00:02:12");
    let cases = [
        (badly_timed, "invalid_time"),
        (json!({ "op": "delete", "layer_id": "+1" }), "invalid_id"),
        (
            json!({ "op": "update", "layer_id": layer, "style": { "color": "blanc" } }),
            "invalid_color",
        ),
        (
            json!({ "op": "update", "layer_id": layer, "position": { "x": "1/0", "y": "1/2" } }),
            "invalid_position",
        ),
        (json!({ "op": "update", "layer_id": layer }), "empty_update"),
    ];
    for (arguments, code) in cases {
        let named = arguments.to_string();
        let body = refused(&mut session, arguments).await?;
        assert_eq!(body["code"], json!(code), "{named} : {body}");
        assert!(body["details"]["source"].is_null(), "{named} : {body}");
    }
    assert_eq!(inspect(&mut session).await?, before);
    session.end().await?;
    Ok(())
}

#[tokio::test]
async fn an_unknown_field_or_value_is_refused_out_of_schema() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let text = add_track(&mut session, "text", "Titres").await?;
    let layer = create_title(&mut session, &text).await?;

    let mut italic = title_on(&text);
    italic["style"]["italic"] = json!(true);
    let mut unaligned = title_on(&text);
    unaligned["style"]
        .as_object_mut()
        .ok_or("style absent")?
        .remove("align");
    let mut outlined_by_name = title_on(&text);
    outlined_by_name["style"]["outline"] = json!("noir");
    let cases = [
        json!({ "op": "rename", "layer_id": layer }),
        json!({ "op": "delete", "layer_id": layer, "track_id": text }),
        italic,
        unaligned,
        outlined_by_name,
        json!({ "op": "update", "layer_id": layer, "anchor": "middle" }),
        json!({ "op": "update", "layer_id": layer, "style": { "align": "Center" } }),
    ];
    for arguments in cases {
        let named = arguments.to_string();
        let body = refused(&mut session, arguments).await?;
        assert_eq!(body["code"], json!("invalid_params"), "{named} : {body}");
    }
    session.end().await?;
    Ok(())
}

/// Un contour mal écrit se refuse comme tout champ hors schéma : par la
/// phrase de `serde` qui nomme le champ fautif et ce qui était attendu
/// (ADR 0007, « Erreurs »), et non par un « aucune variante ne
/// correspond » qui ne dit ni l'un ni l'autre.
#[tokio::test]
async fn a_malformed_outline_names_the_field_at_fault() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let text = add_track(&mut session, "text", "Titres").await?;
    let layer = create_title(&mut session, &text).await?;
    let cases = [
        (
            json!({ "color": "#000000ff", "width": 2 }),
            "unknown field `width`, expected `color` or `width_px`",
        ),
        (json!({ "color": "#000000ff" }), "missing field `width_px`"),
        (json!("noir"), "unknown variant `noir`, expected `none`"),
        (json!(2), "invalid type: integer `2`"),
    ];
    for (outline, phrase) in cases {
        let style = json!({ "outline": outline });
        let arguments = json!({ "op": "update", "layer_id": layer, "style": style });
        let body = refused(&mut session, arguments).await?;
        assert_eq!(body["code"], json!("invalid_params"), "{body}");
        let message = body["message"].as_str().ok_or("message absent")?;
        assert!(message.contains(phrase), "{phrase} : {message}");
    }
    session.end().await?;
    Ok(())
}
