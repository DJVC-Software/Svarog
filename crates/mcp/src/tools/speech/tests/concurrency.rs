//! Une synthèse en vol, tenue par le moteur ([`Held`]) : elle ne bloque pas
//! les autres outils, et une seconde demande de la même phrase attend son
//! tour au lieu de la repayer.
//!
//! Les épreuves tournent sous `#[tokio::test]`, sur **un seul fil**
//! d'exécuteur : le serveur et l'épreuve s'y partagent tout. Une synthèse
//! tenue sur ce fil le tiendrait entier — aucune autre réponse ne
//! partirait — jusqu'au délai du moteur tenu, puis répondrait la première.
//! C'est l'ordre des réponses qui juge, et une régression fait tomber
//! l'épreuve au lieu de la pendre.
//!
//! **Rien n'est relâché avant d'être entré.** Un relâchement envoyé avant
//! que la synthèse n'entre dans le moteur attendrait dans le canal, et la
//! synthèse le prendrait sans jamais être tenue : l'épreuve ne garderait
//! plus rien. Chacune attend donc que le moteur compte l'entrée
//! ([`entered`]) avant de poser la suite.

use std::time::Duration;

use tokio::time::{Instant, sleep};

use crate::testing::Held;

use super::*;

/// Ce qu'une épreuve attend, au plus, qu'un appel posé entre dans le
/// moteur : un fil à lancer et trois fichiers à sonder, sur un poste chargé.
pub(super) const ENTERING: Duration = Duration::from_secs(10);

/// Ce qu'une épreuve laisse à une seconde synthèse pour entrer dans le
/// moteur pendant que la première y est tenue. Sous le tour de parole, elle
/// n'y entre jamais : l'épreuve attend donc ce délai entier à chaque passe,
/// et c'est ce qui la rend déterministe — sans le tour, la seconde entre en
/// quelques millisecondes.
const RENDEZVOUS: Duration = Duration::from_secs(2);

/// L'appel `tools/call` de `name`, posé sans attendre sa réponse.
pub(super) async fn send_call(
    session: &mut Session,
    name: &str,
    arguments: Value,
) -> Result<u64, Box<dyn StdError>> {
    session
        .send(
            "tools/call",
            json!({ "name": name, "arguments": arguments }),
        )
        .await
}

/// Vrai dès que `held` compte `count` synthèses entrées ; faux si `within`
/// passe avant. L'attente rend la main à l'exécuteur, où le serveur tourne.
pub(super) async fn entered(held: &Held, count: usize, within: Duration) -> bool {
    let deadline = Instant::now() + within;
    while held.entered() < count {
        if Instant::now() >= deadline {
            return false;
        }
        sleep(Duration::from_millis(5)).await;
    }
    true
}

/// Ce que `speech_synthesize` reçoit pour dire « Dobar dan » en serbe.
pub(super) fn dobar_dan() -> Value {
    json!({ "text": "Dobar dan", "voice_id": SERBIAN })
}

#[tokio::test]
async fn timeline_inspect_answers_while_a_synthesis_is_in_flight() -> TestResult {
    let workspace = Workspace::new()?;
    let (held, release) = Held::new(fake(&workspace)?);
    let mut session = session(&workspace, testing::speaking(&held).0)?;
    open(&mut session, &workspace).await?;

    let said = send_call(&mut session, "speech_synthesize", dobar_dan()).await?;
    let inside = entered(&held, 1, ENTERING).await;
    let inspected = send_call(&mut session, "timeline_inspect", json!({})).await?;
    let first = session.next_reply().await?;
    release.send(())?;
    let second = session.next_reply().await?;
    session.end().await?;

    assert!(inside, "la synthèse n'est jamais entrée dans le moteur");
    assert_eq!(
        first["id"],
        json!(inspected),
        "la synthèse a tenu l'exécuteur : {first}"
    );
    assert_ne!(first["result"]["isError"], json!(true), "{first}");
    assert_eq!(second["id"], json!(said), "{second}");
    if ffprobe_present()? {
        assert_ne!(second["result"]["isError"], json!(true), "{second}");
    }
    Ok(())
}

/// Deux demandes de la même phrase en vol ensemble : la seconde n'entre
/// pas dans le moteur tant que la première y est, puis reprend le fichier
/// rangé. Sans le tour de parole, elle y entrerait — la phrase absente du
/// dossier, puisque la première est tenue —, et la paierait.
#[tokio::test]
async fn the_same_phrase_asked_twice_at_once_is_paid_once() -> TestResult {
    let workspace = Workspace::new()?;
    let fake = fake(&workspace)?;
    let (held, release) = Held::new(Arc::clone(&fake));
    let mut session = session(&workspace, testing::speaking(&held).0)?;
    open(&mut session, &workspace).await?;

    send_call(&mut session, "speech_synthesize", dobar_dan()).await?;
    let first_inside = entered(&held, 1, ENTERING).await;
    send_call(&mut session, "speech_synthesize", dobar_dan()).await?;
    let second_inside = entered(&held, 2, RENDEZVOUS).await;
    release.send(())?;
    let replies = [session.next_reply().await?, session.next_reply().await?];
    session.end().await?;

    assert!(first_inside, "la première synthèse n'est jamais entrée");
    assert!(!second_inside, "la seconde est entrée pendant la première");
    assert_eq!(fake.synthesized(), 1);
    if ffprobe_present()? {
        let mut reused: Vec<Value> = replies
            .iter()
            .map(|reply| reply["result"]["structuredContent"]["reused"].clone())
            .collect();
        reused.sort_by_key(Value::to_string);
        assert_eq!(reused, [json!(false), json!(true)], "{replies:?}");
    }
    Ok(())
}
