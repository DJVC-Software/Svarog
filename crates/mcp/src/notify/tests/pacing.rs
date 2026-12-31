//! Le rythme du relais : sous des écritures qui s'enchaînent, un abonné
//! qui lit n'apprend qu'une notification par quart de seconde au plus, et
//! l'écriture la plus tardive lui est toujours dite.

use std::time::Duration;

use tokio::time::Instant;

use super::*;

/// Dix écritures d'affilée, toutes au même instant de l'horloge arrêtée :
/// la fenêtre, abonnée et qui lit, apprend la première sur-le-champ, puis
/// une seule notification pour les neuf autres, un quart de seconde au
/// moins après ; et plus rien.
///
/// Tue, mutation jouée : le délai du relais retiré, une notification par
/// écriture ou presque.
#[tokio::test(start_paused = true)]
async fn writes_in_a_row_reach_a_subscriber_at_most_once_a_quarter_second() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut agent) = on_a_cut(&workspace).await?;
    let fade = fade(&mut agent).await?;
    let removal = removal(&fade);
    let mut window = subscribed(&server).await?;

    let start = Instant::now();
    for _ in 0..5 {
        done(&mut agent, "timeline_edit", fade.clone()).await?;
        done(&mut agent, "timeline_edit", removal.clone()).await?;
    }
    window.notified(2).await?;
    let second = start.elapsed();
    assert!(
        second >= Duration::from_millis(250),
        "seconde notification à {second:?}"
    );
    assert_eq!(updates(&mut window).await?, 2);

    agent.end().await?;
    window.end().await?;
    Ok(())
}
