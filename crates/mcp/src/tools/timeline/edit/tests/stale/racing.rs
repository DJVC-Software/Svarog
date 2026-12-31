//! La garde et l'écriture sous une seule prise du verrou : plusieurs
//! sessions qui ont lu le même clip rognent en même temps, et une seule
//! écrit.

use std::error::Error as StdError;

use super::*;

/// Les sessions qui rognent en même temps, sur quatre fils.
const RACERS: usize = 8;

/// Les manches, chacune sur le clip que la précédente a laissé : deux
/// écritures pour le poser et une par manche tiennent sous la profondeur
/// d'historique du serveur d'épreuve (100), au-delà de laquelle le rang
/// cesse d'avancer.
const ROUNDS: i64 = 60;

/// Ce qu'une manche retire au clip : une trame de 25 i/s, en millièmes.
const FRAME_MS: i64 = 40;

/// Le code du refus de l'appel `trim` de `session`, ou `None` s'il a
/// écrit. L'erreur revient en texte : celle de la session n'est pas
/// `Send`, et ne traverserait pas la jonction de la tâche.
async fn attempt(mut session: Session, trim: Value) -> Result<Option<String>, String> {
    let result = session
        .call(EDIT, trim)
        .await
        .map_err(|error| error.to_string())?;
    session.end().await.map_err(|error| error.to_string())?;
    if result["isError"] != json!(true) {
        return Ok(None);
    }
    let code = result["structuredContent"]["code"].as_str();
    Ok(Some(code.unwrap_or_default().to_owned()))
}

/// Les codes que rendent `RACERS` sessions neuves lançant `trim` en même
/// temps sur `server`, un par session, `None` pour qui a écrit.
async fn race(
    server: &SvarogServer,
    trim: &Value,
) -> Result<Vec<Option<String>>, Box<dyn StdError>> {
    let racers: Vec<_> = (0..RACERS)
        .map(|_| Session::serve(server.clone()))
        .map(|session| tokio::spawn(attempt(session, trim.clone())))
        .collect();
    let mut codes = Vec::new();
    for racer in racers {
        codes.push(racer.await??);
    }
    Ok(codes)
}

/// À chaque manche, huit sessions ont lu le même clip et en rognent la
/// sortie d'une trame avec ce qu'elles ont lu : la première écriture
/// change le clip, et les sept autres le trouvent changé. Une seule écrit,
/// les autres sont refusées par `stale_clip`, et le rang n'avance que
/// d'un. Une garde jugée sous une prise du verrou et l'écriture sous une
/// autre laisserait passer deux écritures tombées entre les deux prises,
/// et le clip reculerait de deux trames.
///
/// L'entrelacement n'est pas provoqué, il est rendu probable : huit
/// sessions sur quatre fils, soixante manches. Aucun point d'arrêt ne
/// s'insère entre deux prises que le code juste ne fait pas.
#[tokio::test(flavor = "multi_thread", worker_threads = 4)]
async fn of_many_sessions_trimming_the_clip_they_all_read_only_one_writes() -> TestResult {
    let Some(media) = fixture()? else {
        return Ok(());
    };
    let workspace = Workspace::new()?;
    let mut bench = Bench::new(&workspace, &media, &[(0, 2, 8)]).await?;
    let clip = bench.clips[0].clone();
    for round in 1..=ROUNDS {
        let (page, entry) = read(&mut bench.a, &clip).await?;
        let trim = json!({
            "op": "trim", "clip_id": clip, "edge": "out", "delta": "-1/25", "mode": "plain",
            "seen": seen(&entry),
        });
        let codes = race(&bench.server, &trim).await?;
        let written = codes.iter().filter(|code| code.is_none()).count();
        assert_eq!(written, 1, "manche {round} : {codes:?}");
        let stale = Some("stale_clip".to_owned());
        assert!(
            codes.iter().all(|code| code.is_none() || *code == stale),
            "{codes:?}"
        );
        let (after, entry) = read(&mut bench.b, &clip).await?;
        let before = page["history_position"].as_u64().ok_or("rang absent")?;
        assert_eq!(
            after["history_position"],
            json!(before + 1),
            "manche {round}"
        );
        let end = 8_000 - FRAME_MS * round;
        let end = format!("00:00:{:02}.{:03}", end / 1_000, end % 1_000);
        assert_eq!(entry["end_display"], json!(end), "manche {round}");
    }
    bench.end().await
}
