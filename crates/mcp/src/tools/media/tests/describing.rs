//! `media_info` : ce qu'un média décrit porte, l'image qui l'accompagne,
//! et ce que l'outil refuse.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::*;

/// Le type MIME que des octets d'image portent dans leur signature.
///
/// C'est l'oracle : il ne lit pas la table de l'adaptateur, il lit le
/// fichier. Intervertir les deux bras de `mime()` ferait annoncer WebP à
/// des octets PNG, et c'est ce que le client décoderait.
fn signature(bytes: &[u8]) -> Option<&'static str> {
    // Les deux signatures publiées : celle de la spécification PNG, et
    // le conteneur RIFF dont le quatrième mot dit WEBP.
    const PNG: &[u8] = b"\x89PNG\r\n\x1a\n";
    if bytes.starts_with(PNG) {
        return Some("image/png");
    }
    let webp = bytes.starts_with(b"RIFF") && bytes.get(8..12) == Some(b"WEBP".as_slice());
    webp.then_some("image/webp")
}

/// Le critère d'acceptation du ticket : `media_info` rend une image
/// visible. Elle part en **bloc image** du protocole, à côté de l'objet de
/// réponse — jamais en base64 dedans (ADR 0007) —, avec le type MIME du
/// format que le port a écrit.
#[tokio::test]
async fn a_described_medium_carries_its_streams_and_its_thumbnail_as_an_image_block() -> TestResult
{
    let Some(media) = fixture("testsrc-1080p-10s.mp4")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let result = session
        .call("media_info", json!({ "media_id": id }))
        .await?;
    let described = success(&result)?.clone();
    session.end().await?;

    assert_eq!(
        described["file_name"],
        json!("testsrc-1080p-10s.mp4"),
        "{described}"
    );
    assert_eq!(
        described["info"]["duration_display"],
        json!("00:00:10.000"),
        "{described}"
    );
    assert_eq!(described["thumbnail"], json!("attached"), "{described}");
    // Le fichier même, pour une extension qui doit le lire (SV-536).
    assert_eq!(described["path"], json!(media), "{described}");
    // Le bloc texte que `CallToolResult::structured` pose, puis l'image.
    let blocks = result["content"]
        .as_array()
        .ok_or_else(|| format!("blocs absents : {result}"))?;
    let image = blocks
        .iter()
        .find(|block| block["type"] == json!("image"))
        .ok_or_else(|| format!("aucun bloc image : {result}"))?;
    let data = image["data"]
        .as_str()
        .ok_or_else(|| format!("image sans données : {image}"))?;
    // Les octets se décodent, et leur signature est celle du type annoncé :
    // un client lit ce qu'on lui dit de lire.
    let bytes = STANDARD.decode(data)?;
    let read =
        signature(&bytes).ok_or_else(|| format!("ni PNG ni WebP : {:?}", bytes.get(..12)))?;
    assert_eq!(image["mimeType"], json!(read), "{image}");
    Ok(())
}

/// Un média sans image n'a pas de vignette, et ce n'est pas un refus : la
/// réponse le dit, et aucun bloc image ne part.
#[tokio::test]
async fn a_medium_without_an_image_is_described_without_a_thumbnail() -> TestResult {
    let Some(media) = fixture("sine-440-10s.wav")? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let id = imported_id(&import(&mut session, &media).await?)?;
    let result = session
        .call("media_info", json!({ "media_id": id }))
        .await?;
    let described = success(&result)?.clone();
    session.end().await?;

    assert_eq!(described["thumbnail"], json!("no_image"), "{described}");
    assert_eq!(described["has_proxy"], json!(false), "{described}");
    assert_eq!(
        described["info"]["streams"][0]["kind"],
        json!("audio"),
        "{described}"
    );
    let images = result["content"].as_array().map(|blocks| {
        blocks
            .iter()
            .filter(|b| b["type"] == json!("image"))
            .count()
    });
    assert_eq!(images, Some(0), "{result}");
    Ok(())
}

/// Un identifiant qui n'est pas la forme décimale d'un entier est refusé
/// par la frontière, avec le nom du paramètre : le schéma ne sait pas dire
/// cette forme-là, l'outil si.
#[tokio::test]
async fn an_identifier_that_is_not_a_decimal_integer_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let mut refused_codes = Vec::new();
    // Un décimal, un zéro en tête, un préfixe de famille, rien du tout :
    // quatre écritures qu'un agent pourrait composer au lieu de recopier.
    for forged in ["1.0", "007", "media:1", ""] {
        let result = session
            .call("media_info", json!({ "media_id": forged }))
            .await?;
        let refused = refusal(&result)?;
        assert_eq!(
            refused["details"]["parameter"],
            json!("media_id"),
            "{forged}"
        );
        refused_codes.push(refused["code"].clone());
    }
    session.end().await?;

    assert_eq!(refused_codes, vec![json!("invalid_id"); 4]);
    Ok(())
}

/// Un identifiant bien écrit que l'index ne connaît pas est le refus du
/// domaine, sous son code : l'agent lit `media_unknown_media` et sait que
/// c'est le média, non son écriture, qui est en cause.
#[tokio::test]
async fn a_medium_the_index_does_not_know_is_refused_by_the_domain() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = opened(&workspace).await?;
    let result = session
        .call("media_info", json!({ "media_id": "4096" }))
        .await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("media_unknown_media"), "{refused}");
    assert_eq!(refused["details"]["id"], json!("4096"), "{refused}");
    Ok(())
}

/// Sans projet ouvert, l'index est vide : dire d'un média qu'il est
/// inconnu tromperait l'agent sur la cause.
#[tokio::test]
async fn describing_without_an_open_project_is_refused() -> TestResult {
    let workspace = Workspace::new()?;
    let mut session = session(&workspace)?;
    let result = session
        .call("media_info", json!({ "media_id": "1" }))
        .await?;
    let refused = refusal(&result)?;
    session.end().await?;

    assert_eq!(refused["code"], json!("no_project"), "{refused}");
    Ok(())
}
