//! Une lecture pendant que huit sessions écrivent (ADR 0016) : chaque
//! lecture est un seul état.
//!
//! Chaque écrivaine pose un fondu sur la coupe, puis le défait par
//! `timeline_undo`, à tour de rôle avec les autres. Toute écriture qui
//! aboutit change la présence du fondu, et l'historique ne porte jamais
//! qu'une pose : son rang vaut 1 avec le fondu, 0 sans. Une pose sur une
//! coupe déjà fondue aboutit sans rien écrire, un retour sans rien à
//! défaire est refusé : aucun des deux ne touche ni au rang ni au fondu.
//! Une lecture qui prendrait le rang sous une prise du verrou et la
//! timeline sous une autre lirait, quand une écriture tombe entre les
//! deux, un rang de 1 sans fondu ou de 0 avec.
//!
//! L'entrelacement n'est pas provoqué, il est rendu probable, comme dans
//! `tools/project/tests/sessions.rs` : huit écrivaines et une lectrice sur
//! quatre fils, qui lit sans pause tant qu'une écrivaine travaille.

use tokio::task::JoinHandle;

use super::*;

/// Les sessions qui écrivent en même temps.
const WRITERS: usize = 8;

/// Les poses de chacune, chaque pose suivie d'un retour. À cinquante, la
/// lecture sous deux prises du verrou a passé deux passes sur cinq ; à
/// quatre cents, elle est tombée aux dix passes jouées, et l'épreuve dure
/// moins d'une seconde au profil de test.
const TURNS: usize = 400;

/// `TURNS` poses de `fade` par `session`, chacune défaite aussitôt.
/// L'erreur revient en texte : celle de la session n'est pas `Send`, et ne
/// traverserait pas la jonction de la tâche.
async fn toggling(mut session: Session, fade: Value) -> Result<(), String> {
    for _ in 0..TURNS {
        for (tool, arguments) in [
            ("timeline_edit", fade.clone()),
            ("timeline_undo", json!({})),
        ] {
            session
                .call(tool, arguments)
                .await
                .map_err(|error| error.to_string())?;
        }
    }
    session.end().await.map_err(|error| error.to_string())
}

/// La présence du fondu dans `state`, après avoir vérifié que son rang dit
/// la même chose.
fn one_state(state: &Value) -> Result<bool, Box<dyn StdError>> {
    let faded = faded(state)?;
    let undo = if faded {
        json!("set_transition")
    } else {
        Value::Null
    };
    let said = (&state["history_position"], &state["next_undo"]);
    if said != (&json!(u64::from(faded)), &undo) {
        return Err(format!(
            "deux états dans une lecture : fondu {faded}, {}",
            rank(state)
        )
        .into());
    }
    Ok(faded)
}

/// Sous huit sessions qui écrivent, chaque lecture dit un rang qui est
/// celui de sa timeline ; et des lectures ont vu la coupe nue comme
/// fondue, sans quoi l'épreuve n'aurait rien lu d'autre qu'un état.
///
/// Tue, mutations jouées : le rang lu sous une prise du verrou, la
/// timeline et les médias sous une autre (dix passes sur dix) ; la
/// position figée à zéro ; le rang imbriqué.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn a_read_under_eight_writing_sessions_is_always_one_state() -> TestResult {
    let workspace = Workspace::new()?;
    let (server, mut reader) = on_a_cut(&workspace).await?;
    let fade = fade(&mut reader).await?;
    let writers: Vec<JoinHandle<Result<(), String>>> = (0..WRITERS)
        .map(|_| tokio::spawn(toggling(Session::serve(server.clone()), fade.clone())))
        .collect();
    // Nue, fondue : combien de lectures ont vu chacune.
    let mut seen = [0_usize; 2];
    while !writers.iter().all(JoinHandle::is_finished) {
        let faded = one_state(&current(&mut reader).await?)?;
        seen[usize::from(faded)] += 1;
    }
    for writer in writers {
        writer.await??;
    }
    reader.end().await?;
    assert!(
        seen.iter().all(|&count| count > 0),
        "nue, fondue : {seen:?}"
    );
    Ok(())
}
