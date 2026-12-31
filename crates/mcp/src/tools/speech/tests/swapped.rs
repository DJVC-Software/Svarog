//! Un `voix/` remplacé par un lien vers le dehors pendant qu'un appel
//! attend — la fin de sa synthèse, ou son tour — ne reçoit rien, ne fait
//! rien payer de plus et ne fait rien importer du dehors : les racines se
//! rejugent avant chaque écriture (`engine.rs`), et le fichier au chemin
//! exact avant l'import (`tools/speech.rs`).
//!
//! Le remplacement se fait pendant qu'une synthèse est tenue en vol
//! ([`Held`]) : c'est la fenêtre que le seul jugement posé avant l'attente
//! laissait ouverte. Sous Windows sans privilège, le lien est une
//! jonction, qu'un utilisateur ordinaire pose (`paths/tests.rs`).
//!
//! **Les appels qui attendent leur tour ont passé le premier jugement.**
//! Le serveur lance une tâche par requête, dans l'ordre de lecture, sur
//! l'exécuteur à un seul fil de l'épreuve, qui les sert dans cet ordre ; la
//! partie synchrone d'un appel — paramètres, verrou du projet, jugement de
//! `voix/` — se joue avant qu'il ne parte sur la réserve bloquante. La
//! réponse d'un `timeline_inspect` posé derrière eux dit donc qu'ils ont
//! tous été jugés sur le vrai `voix/` : sans elle, un appel jugé après le
//! remplacement serait refusé par le premier jugement, pour une autre
//! raison que celle qu'on mesure.

use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;
use std::sync::mpsc::Sender;

use crate::testing::Held;
use crate::tools::paths::tests::link_to;

use super::concurrency::{ENTERING, dobar_dan, entered, send_call};
use super::*;

/// `voix/`, vidé, remplacé par un lien vers `outside`.
fn swap(voix: &Path, outside: &Path) -> Result<(), String> {
    fs::remove_dir_all(voix).map_err(|error| error.to_string())?;
    link_to(outside, voix).map(drop)
}

/// `count` réponses, par identifiant de requête.
async fn replies(
    session: &mut Session,
    count: usize,
) -> Result<BTreeMap<u64, Value>, Box<dyn StdError>> {
    let mut replies = BTreeMap::new();
    for _ in 0..count {
        let reply = session.next_reply().await?;
        let id = reply["id"].as_u64().ok_or("réponse sans identifiant")?;
        replies.insert(id, reply["result"].clone());
    }
    Ok(replies)
}

/// Le code d'un refus ; `null` pour un succès.
fn code(result: Option<&Value>) -> Value {
    result.map_or(Value::Null, |result| {
        result["structuredContent"]["code"].clone()
    })
}

/// Pendant que le moteur dit la phrase, `voix/` devient un lien vers le
/// dehors : le rendu payé n'y est pas rangé, et l'appel est refusé.
#[tokio::test]
async fn a_voice_folder_swapped_during_the_synthesis_receives_nothing() -> TestResult {
    let workspace = Workspace::new()?;
    let outside = workspace.outside("voix");
    fs::create_dir_all(&outside)?;
    let fake = fake(&workspace)?;
    let (held, release) = Held::new(Arc::clone(&fake));
    let mut session = session(&workspace, testing::speaking(&held).0)?;
    open(&mut session, &workspace).await?;

    send_call(&mut session, "speech_synthesize", dobar_dan()).await?;
    let inside = entered(&held, 1, ENTERING).await;
    let swapped = swap(&workspace.path().join("voix"), &outside);
    release.send(())?;
    let reply = session.next_reply().await?;
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;
    let left = files(&outside)?;
    fs::remove_dir_all(&outside)?;

    assert!(inside, "la synthèse n'est jamais entrée dans le moteur");
    swapped?;
    assert_eq!(
        code(reply.get("result")),
        json!("path_outside_roots"),
        "{reply}"
    );
    assert_eq!(left, Vec::<String>::new(), "un fichier est rangé dehors");
    assert_eq!(listed["media"], json!([]), "{listed}");
    assert_eq!(fake.synthesized(), 1);
    Ok(())
}

/// Une phrase dite, puis sa copie dehors sous le même nom : ce qu'un lien
/// substitué à `voix/` ferait trouver à la place de l'original.
async fn said_and_copied_outside(
    session: &mut Session,
    workspace: &Workspace,
    outside: &Path,
) -> Result<PathBuf, Box<dyn StdError>> {
    let said = success(&synthesize(session, "Dobar dan", SERBIAN, None).await?)?.clone();
    let path = said["path"].as_str().ok_or("path absent")?;
    let name = path.strip_prefix("voix/").ok_or("hors de voix/")?;
    fs::create_dir_all(outside)?;
    fs::copy(workspace.path().join("voix").join(name), outside.join(name))?;
    Ok(PathBuf::from(name))
}

/// Trois appels en vol quand `voix/` devient un lien par `swap` : une
/// phrase neuve tenue dans le moteur, la phrase déjà dite, une autre phrase
/// neuve qui attend son tour. Leurs trois résultats, dans cet ordre.
async fn three_in_flight(
    session: &mut Session,
    held: &Held,
    release: &Sender<()>,
    swap: impl FnOnce() -> Result<(), String>,
) -> Result<[Value; 3], Box<dyn StdError>> {
    let new = json!({ "text": "Druga rečenica", "voice_id": SERBIAN });
    let held_call = send_call(session, "speech_synthesize", new).await?;
    if !entered(held, 2, ENTERING).await {
        return Err("la synthèse tenue n'est jamais entrée dans le moteur".into());
    }
    let reused = send_call(session, "speech_synthesize", dobar_dan()).await?;
    let fresh = json!({ "text": "Treća rečenica", "voice_id": SERBIAN });
    let unpaid = send_call(session, "speech_synthesize", fresh).await?;
    // La barrière de l'en-tête : les deux appels qui attendent leur tour
    // ont été jugés sur le vrai `voix/`.
    session.call("timeline_inspect", json!({})).await?;
    let swapped = swap();
    release.send(())?;
    let replies = replies(session, 3).await?;
    swapped?;
    Ok([held_call, reused, unpaid].map(|id| code(replies.get(&id))))
}

/// Le premier appel, tenu dans le moteur, ne range rien dehors ; la phrase
/// déjà dite, trouvée par le lien, n'est pas importée du dehors ; la phrase
/// neuve qui attendait son tour n'est pas payée.
#[tokio::test]
async fn calls_in_flight_when_the_folder_is_swapped_neither_import_nor_pay() -> TestResult {
    if !ffprobe_present()? {
        return Ok(());
    }
    let workspace = Workspace::new()?;
    let outside = workspace.outside("voix");
    let fake = fake(&workspace)?;
    let (held, release) = Held::new(Arc::clone(&fake));
    let mut session = session(&workspace, testing::speaking(&held).0)?;
    open(&mut session, &workspace).await?;
    release.send(())?;
    let copied = said_and_copied_outside(&mut session, &workspace, &outside).await?;
    let voix = workspace.path().join("voix");
    let codes = three_in_flight(&mut session, &held, &release, || swap(&voix, &outside)).await;
    let listed = success(&session.call("media_list", json!({})).await?)?.clone();
    session.end().await?;
    let left = files(&outside)?;
    fs::remove_dir_all(&outside)?;

    let refused = json!("path_outside_roots");
    assert_eq!(codes?, [refused.clone(), refused.clone(), refused]);
    assert_eq!(
        left,
        [copied.to_string_lossy().into_owned()],
        "rangé dehors"
    );
    assert_eq!(
        listed["media"].as_array().map(Vec::len),
        Some(1),
        "{listed}"
    );
    assert_eq!(fake.synthesized(), 2, "la phrase neuve a été payée");
    Ok(())
}
