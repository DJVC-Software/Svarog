//! Le cycle d'un rendu, du nom qu'il reçoit à l'état où il s'arrête.
//!
//! Un seul fil de rendu, et un moteur qui ne finit que sur ordre : le
//! rendu qu'on tient occupe la place, celui qui suit reste en attente, et
//! la transcription se relit entière et dans l'ordre. Rien n'est
//! échantillonné « pendant que ça tourne ».

use std::sync::Arc;

use serde_json::json;
use svarog_render::Error;
use svarog_timeline::LayerId;

use crate::testing::{TestResult, Workspace};

use super::{
    CANCEL, ELAPSED_MILLIS, Outcome, STATUS, Script, bench, finished, measured, refusal, scripted,
    start, state, success, until,
};

/// Les cinq champs d'un rendu sont toujours là, et ses trois états se
/// suivent dans cet ordre sur un même rendu. Rendre `"queued"` en dur, ou
/// une progression toujours nulle, fait tomber une étape de la
/// transcription.
#[tokio::test]
async fn a_submitted_render_goes_queued_then_running_then_done_in_that_order() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let held = start(&mut session, &workspace, "tenu.mp4").await?;
    let watched = start(&mut session, &workspace, "observé.mp4").await?;
    until(&mut session, &held, "running").await?;

    // Le premier occupe le seul fil : le second ne peut pas avoir commencé.
    let mut transcript = Vec::new();
    let queued = state(&mut session, &watched).await?;
    transcript.push(queued["status"].clone());
    assert_eq!(queued["progress"], json!(null), "{queued}");
    assert_eq!(queued["result"], json!(null), "{queued}");
    assert_eq!(queued["error"], json!(null), "{queued}");

    script.release(1);
    until(&mut session, &held, "done").await?;
    let running = until(&mut session, &watched, "running").await?;
    transcript.push(running["status"].clone());
    assert_eq!(running["progress"]["percent"], json!(43), "{running}");
    assert_eq!(running["progress"]["out_time"], json!("24/5"), "{running}");
    assert_eq!(
        running["progress"]["out_time_display"],
        json!("00:00:04.800"),
        "{running}"
    );
    assert_eq!(running["progress"]["frame"], json!(120), "{running}");
    // La cadence mesurée, dans la même écriture `"num/den"` que la
    // vitesse : les deux passent par `rate()`, et ce champ publié n'était
    // affirmé nulle part.
    assert_eq!(running["progress"]["fps"], json!("2497/100"), "{running}");
    assert_eq!(running["progress"]["speed"], json!("51/50"), "{running}");

    script.release(1);
    transcript.push(until(&mut session, &watched, "done").await?["status"].clone());
    session.end().await?;
    assert_eq!(
        transcript,
        vec![json!("queued"), json!("running"), json!("done")]
    );
    Ok(())
}

/// Ce qu'un rendu fini publie : le nom du fichier écrit et non son chemin,
/// la durée rendue et le temps d'horloge, chacun dans les deux écritures
/// de l'ADR 0007. Publier les millièmes en entier, ou arrondir à la
/// seconde, fait tomber ces égalités.
#[tokio::test]
async fn a_done_render_publishes_its_file_name_and_both_writings_of_its_two_times() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let id = start(&mut session, &workspace, "sortie.mp4").await?;
    script.release(1);
    let done = until(&mut session, &id, "done").await?;
    session.end().await?;

    let result = &done["result"];
    assert_eq!(result["file_name"], json!("sortie.mp4"), "{result}");
    assert_eq!(result["duration"], json!("5/1"), "{result}");
    assert_eq!(
        result["duration_display"],
        json!("00:00:05.000"),
        "{result}"
    );
    // 1234 millièmes, écrits comme tous les temps du contrat : la
    // fraction exacte et réduite — 1234/1000 vaut 617/500 —, et la même
    // valeur en clair.
    assert_eq!(ELAPSED_MILLIS, 1_234);
    assert_eq!(result["elapsed"], json!("617/500"), "{result}");
    assert_eq!(result["elapsed_display"], json!("00:00:01.234"), "{result}");
    assert_eq!(done["progress"], json!(null), "{done}");
    assert_eq!(done["error"], json!(null), "{done}");
    Ok(())
}

/// Un rendu qui échoue n'est pas un appel qui échoue : `isError` reste
/// faux et le refus voyage dans le champ `error`, sous le code que la
/// table du domaine donne à la variante que le moteur a nommée. En faire
/// un refus mettrait en erreur une page entière pour un rendu sur
/// cinquante.
#[tokio::test]
async fn a_failed_render_is_not_an_error_result_and_carries_the_variant_the_engine_named()
-> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let layer: LayerId = serde_json::from_value(json!(1))?;
    let mut session = bench(
        &workspace,
        scripted(
            &script,
            Vec::new(),
            Outcome::Failed(Error::FontNotFound { layer }),
        ),
    )
    .await?;
    let id = start(&mut session, &workspace, "sortie.mp4").await?;
    script.release(1);
    let failed = until(&mut session, &id, "failed").await?;
    // La page entière, pas seulement la ligne : c'est `isError` du
    // résultat qui doit rester faux.
    let page = session.call(STATUS, json!({ "render_id": id })).await?;
    success(&page)?;
    session.end().await?;

    assert_eq!(failed["error"]["code"], json!("font_not_found"), "{failed}");
    assert_eq!(failed["error"]["details"]["layer"], json!("1"), "{failed}");
    assert_eq!(failed["result"], json!(null), "{failed}");
    Ok(())
}

/// Un rendu arrêté s'arrête `cancelled`, et non `failed` sous l'erreur
/// d'annulation : la CLI (SV-172) sort en 4 à l'interruption et en 3 à
/// l'échec, et confondre les deux lui ôterait la distinction. L'arrêt est
/// de plus reçu par le moteur, pas seulement demandé.
#[tokio::test]
async fn a_running_render_that_is_cancelled_ends_cancelled_and_the_engine_saw_the_demand()
-> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, vec![measured(43)?], Outcome::Done(finished()?)),
    )
    .await?;
    let id = start(&mut session, &workspace, "sortie.mp4").await?;
    until(&mut session, &id, "running").await?;

    // Déjà pris : l'arrêt est une demande, honorée entre deux blocs.
    let asked = session.call(CANCEL, json!({ "render_id": id })).await?;
    assert_eq!(success(&asked)?["status"], json!("running"), "{asked}");
    let cancelled = until(&mut session, &id, "cancelled").await?;
    session.end().await?;

    assert_eq!(cancelled["error"], json!(null), "{cancelled}");
    assert_eq!(cancelled["result"], json!(null), "{cancelled}");
    // Aucun droit de finir n'a été donné : le seul chemin vers cet état
    // passe par l'annulation que le moteur a lue.
    assert!(script.saw_cancel(), "le moteur n'a jamais vu la demande");
    Ok(())
}

/// Un rendu encore en attente s'arrête sur place : aucun processus ne
/// naît, et le compteur du moteur le prouve. Armer le drapeau sans retirer
/// la tâche de l'attente le ferait monter.
#[tokio::test]
async fn cancelling_a_queued_render_never_reaches_the_engine() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let held = start(&mut session, &workspace, "tenu.mp4").await?;
    let queued = start(&mut session, &workspace, "jamais.mp4").await?;
    until(&mut session, &held, "running").await?;
    assert_eq!(script.started(), 1, "un seul rendu a atteint le moteur");

    let stopped = session.call(CANCEL, json!({ "render_id": queued })).await?;
    // Sans attendre : la file le retire de son attente sous son verrou.
    assert_eq!(
        success(&stopped)?["status"],
        json!("cancelled"),
        "{stopped}"
    );
    script.release(1);
    until(&mut session, &held, "done").await?;
    assert_eq!(
        script.started(),
        1,
        "le rendu annulé a tout de même démarré"
    );
    assert_eq!(
        state(&mut session, &queued).await?["status"],
        json!("cancelled")
    );
    session.end().await?;
    Ok(())
}

/// Arrêter deux fois rend le même état, sans refus (ADR 0007) : un agent
/// qui reprend après une coupure rappelle, et un refus lui ferait croire
/// que sa première demande n'a pas porté.
#[tokio::test]
async fn cancelling_twice_reports_the_same_state_without_refusing() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let held = start(&mut session, &workspace, "tenu.mp4").await?;
    let queued = start(&mut session, &workspace, "jamais.mp4").await?;
    until(&mut session, &held, "running").await?;

    let first = session.call(CANCEL, json!({ "render_id": queued })).await?;
    let second = session.call(CANCEL, json!({ "render_id": queued })).await?;
    session.end().await?;
    assert_ne!(first["isError"], json!(true), "{first}");
    assert_ne!(second["isError"], json!(true), "{second}");
    assert_eq!(success(&first)?, success(&second)?);
    Ok(())
}

/// Chaque appel lance un rendu de plus (ADR 0007) : deux demandes
/// identiques sont deux rendus, et l'identifiant rendu se recopie tel quel
/// dans les deux autres outils. Dédoublonner sur le chemin de sortie, ou
/// rendre l'identifiant en nombre JSON, fait tomber ce test.
#[tokio::test]
async fn two_identical_starts_are_two_renders_whose_identifiers_round_trip() -> TestResult {
    let workspace = Workspace::new()?;
    let script = Arc::new(Script::default());
    let mut session = bench(
        &workspace,
        scripted(&script, Vec::new(), Outcome::Done(finished()?)),
    )
    .await?;
    let first = start(&mut session, &workspace, "sortie.mp4").await?;
    let second = start(&mut session, &workspace, "sortie.mp4").await?;
    assert_ne!(first, second);

    // Recopié tel quel, sans être relu ni réécrit par l'agent.
    assert_eq!(state(&mut session, &first).await?["id"], json!(first));
    let stopped = session.call(CANCEL, json!({ "render_id": second })).await?;
    assert_eq!(success(&stopped)?["id"], json!(second), "{stopped}");
    // Le même identifiant en nombre n'est pas la même chose : une seule
    // grammaire à la frontière.
    let refused = session
        .call(STATUS, json!({ "render_id": first.parse::<u64>()? }))
        .await?;
    assert_eq!(refusal(&refused)?["code"], json!("invalid_params"));
    script.release(2);
    session.end().await?;
    Ok(())
}
