//! Chaque clip : s'il sort au rendu, sa vitesse, son groupe de liens.
//!
//! Chaque épreuve lit les trois clips de [`written`], dont les états se
//! croisent ([`Drawn`]) : un champ tiré d'un autre se trompe sur l'un
//! d'eux.

use super::*;

/// Les deux clips désactivés le disent, l'un lié et accéléré, l'autre seul
/// à vitesse normale ; le plan actif le dit aussi, sans quoi un champ
/// toujours faux passerait.
///
/// Tue : `enabled` toujours vrai ; tiré du lien, qui rendrait la voix
/// active ; tiré de la vitesse, qui rendrait le plan seul actif.
#[tokio::test]
async fn a_disabled_clip_reads_enabled_false_beside_an_enabled_one() -> TestResult {
    let workspace = Workspace::new()?;
    let (mut session, _, drawn) = opened(&workspace).await?;
    let read = inspected(&mut session).await?;
    session.end().await?;
    assert_eq!(clip(&read, drawn.steady)?["enabled"], json!(true), "{read}");
    assert_eq!(clip(&read, drawn.voice)?["enabled"], json!(false), "{read}");
    assert_eq!(clip(&read, drawn.lone)?["enabled"], json!(false), "{read}");
    Ok(())
}

/// Une fraction, comme une cadence : ni `2`, ni `2.0`, et sans `_display`,
/// qui dirait un temps (ADR 0007 § Temps). Seule la voix est accélérée ;
/// les deux plans, l'un actif et l'autre non, restent à `1/1`.
///
/// Tue : `1/1` figé ; un flottant ; la vitesse tirée de `enabled`, qui
/// accélérerait le plan seul ; tirée du lien, qui accélérerait le plan lié.
#[tokio::test]
async fn a_clip_reads_its_speed_as_a_fraction() -> TestResult {
    let workspace = Workspace::new()?;
    let (mut session, _, drawn) = opened(&workspace).await?;
    let read = inspected(&mut session).await?;
    session.end().await?;
    let voice = clip(&read, drawn.voice)?;
    assert_eq!(voice["speed"], json!("2/1"), "{read}");
    assert_eq!(voice.get("speed_display"), None, "{read}");
    assert_eq!(clip(&read, drawn.steady)?["speed"], json!("1/1"), "{read}");
    assert_eq!(clip(&read, drawn.lone)?["speed"], json!("1/1"), "{read}");
    Ok(())
}

/// Le même identifiant pour les deux membres, celui que le domaine a rendu
/// en les liant, alors qu'ils sont sur deux pistes et que l'un est actif,
/// l'autre non ; `null` écrit, et non absent, pour le plan lié à rien.
///
/// Tue : un groupe à lui pour le plan seul ; l'identifiant de chaque clip
/// pris pour celui de son groupe ; le groupe tiré de `enabled` ou de la
/// vitesse.
#[tokio::test]
async fn two_linked_clips_share_one_link_group_id_and_a_lone_clip_reads_null() -> TestResult {
    let workspace = Workspace::new()?;
    let (mut session, _, drawn) = opened(&workspace).await?;
    let read = inspected(&mut session).await?;
    session.end().await?;
    let group = decimal(drawn.group)?;
    assert_eq!(clip(&read, drawn.steady)?["link_group_id"], group, "{read}");
    assert_eq!(clip(&read, drawn.voice)?["link_group_id"], group, "{read}");
    let lone = clip(&read, drawn.lone)?;
    assert_eq!(lone.get("link_group_id"), Some(&Value::Null), "{read}");
    Ok(())
}
