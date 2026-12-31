//! Le critère de SV-148 jusqu'au son rendu : une phrase dite par
//! `speech_synthesize`, posée par `timeline_edit insert` sur une piste
//! audio à 1 s, s'entend dans le fichier que `render_start` écrit — de 1 s
//! à 2,48 s, et nulle part ailleurs.
//!
//! **Posée sur la trame** (SV-266) : la phrase dure 1,5 s, soit 37,5
//! trames à 25 i/s, et sa fin tomberait entre deux. Elle se pose ramenée
//! à la trame précédente, 37 trames, comme la description de l'outil le
//! dit ; le reste de la phrase n'est pas joué.
//!
//! **Tout passe par le protocole, sauf le moteur de synthèse.** Les outils
//! sont ceux du serveur, appelés par `tools/call` sur une session réelle ;
//! l'import sonde par ffprobe ; la file de rendu est bâtie comme celle du
//! binaire, sur le ffmpeg du poste ([`Machine`]), et rend en `youtube_1080p`.
//! Le moteur, lui, est un faux ([`Tone`]) qui dit tout texte par un sinus
//! de 440 Hz d'une seconde et demie : le binaire livré n'a pas de porte
//! par où lui en passer un, et ne doit pas en avoir. Le câblage du binaire
//! est éprouvé à part, refus par refus (`cmd/svarog-mcp/tests/speech.rs`) ;
//! ce qui est éprouvé ici est tout ce qui suit le moteur — le rangement
//! dans `voix/`, l'import, la pose, le rendu.
//!
//! **Un plan muet sous la voix** : la fixture sans piste son de `just
//! fixtures`, posée de 0 à 4 s. Hors de la voix, le rendu ne porte donc
//! que le silence que le compilateur met sous un média muet et dans le trou
//! de la piste audio ; tout son qui s'y entend viendrait de la voix mal
//! posée.
//!
//! **Ce qui se juge** (`listen.rs`), par fenêtres de 50 ms : dans
//! `[1,05 s ; 2,43 s)`, le sinus domine chaque fenêtre ; dans
//! `[0 ; 0,95 s)` et `[2,53 s ; 4 s)`, aucun échantillon ne s'écarte du
//! silence. La fenêtre de part et d'autre de chaque bord n'est pas jugée :
//! l'encodeur AAC y étale l'attaque et l'extinction du sinus.
//!
//! Relevé sur ce poste le 2026-10-02 (ffmpeg 9.0.1, AAC à 192 kb/s), la
//! voix posée sur 37 trames, par une impression des fenêtres posée pour
//! l'occasion puis retirée : le sinus se relit de 0,3533 à 0,3536 dans
//! chaque fenêtre de 1 000 à 2 400 ms, les témoins sous 0,0001 ; la
//! fenêtre de 2 450 ms, qui porte la fin de la voix à 2 480 ms, à 0,2110 ;
//! celle de 950 ms culmine à 0,0019 — l'étalement de l'encodeur, au-dessus
//! de [`QUIET`] ; toutes les autres, de 0 à 900 ms et de 2 500 à 3 950 ms,
//! ont une crête nulle à la quatrième décimale.

use std::time::{Duration, Instant};

use self::listen::{WINDOW_MS, Window};
use self::tone::Tone;
use super::*;
use crate::testing::Machine;

mod listen;
mod tone;

/// La fixture muette : 5 s de mire 1280 × 720 à 25 i/s, sans piste son.
const PLAN: &str = "testsrc-720p-noaudio-5s.mp4";

/// Où la voix est posée, en millisecondes et tel que l'outil le lit.
const AT_MS: u32 = 1_000;
const AT: &str = "1/1";

/// Ce que le moteur dit dure 1,5 s, 72 000 échantillons à 48 kHz, soit
/// 37,5 trames à 25 i/s ; ce qui s'en pose, 37 trames, la trame qui
/// précède, comptée à la main.
const LAID: &str = "37/25";
const LAID_MS: u32 = 1_480;

/// La fenêtre non jugée de part et d'autre de chaque bord de la voix.
const EDGE_MS: u32 = WINDOW_MS;

/// Le moteur dit le sinus à mi-échelle, 0,5, en mono ; le mélange en
/// stéréo du rendu le pose dans chaque canal à 3 dB de moins, 0,354 — ce
/// que le relevé de l'en-tête donne. Le seuil en garde une marge pour un
/// autre encodeur ; une fenêtre muette rend zéro.
const SOUND: f64 = 0.25;

/// Le sinus domine les témoins d'au moins ce rapport là où il sonne :
/// relevé, plus de 3 000 fois.
const OVER_WITNESS: f64 = 100.0;

/// Au-delà de cette crête, une fenêtre n'est plus silencieuse : 33 pas
/// d'un échantillon 16 bits.
const QUIET: f64 = 0.001;

/// Le pas entre deux `render_status`.
const POLL: Duration = Duration::from_millis(100);

/// Au-delà, le rendu de 4 s ne finira plus : c'est un échec.
const RENDER_DEADLINE: Duration = Duration::from_secs(120);

#[tokio::test(flavor = "multi_thread", worker_threads = 2)]
async fn a_said_phrase_laid_at_one_second_is_heard_there_in_the_render_and_nowhere_else()
-> TestResult {
    let Some(machine) = Machine::detect().await? else {
        return Ok(());
    };
    let plan = testing::fixtures_dir().join(PLAN);
    if !plan.is_file() {
        return Err(format!(
            "fixture {} absente : lancer `just fixtures`",
            plan.display()
        )
        .into());
    }
    let workspace = Workspace::new()?;
    let tone = Tone::new(testing::synth_dir(workspace.path()))?;
    let speech = testing::speaking(&tone).0;
    let server = testing::assemble(workspace.path(), machine.engine(), speech)?;
    let mut session = Session::serve(server);
    montage(&mut session, &workspace, &plan).await?;
    let said = success(&synthesize(&mut session, "Dobar dan", "ton", None).await?)?.clone();
    lay(&mut session, &said).await?;
    let output = workspace.path().join("montage.mp4");
    render(&mut session, &output).await?;
    session.end().await?;

    assert_eq!(tone.said(), 1, "le moteur a dit la phrase, une fois");
    assert_eq!(said["reused"], json!(false), "{said}");
    assert_eq!(said["duration_display"], json!("00:00:01.500"), "{said}");
    judged(&listen::heard(machine.ffmpeg(), &output)?);
    Ok(())
}

/// Un projet 1280 × 720 à 25 i/s, et le plan muet posé de 0 à 4 s sur une
/// piste vidéo.
async fn montage(session: &mut Session, workspace: &Workspace, plan: &Path) -> TestResult {
    let params = json!({
        "path": project(workspace).to_string_lossy(),
        "name": "Voix rendue",
        "frame_rate": "25/1",
        "resolution": { "width": 1280, "height": 720 },
    });
    success(&session.call("project_new", params).await?)?;
    let import = json!({ "path": plan.to_string_lossy() });
    let media = success(&session.call("media_import", import).await?)?.clone();
    let track = track(session, "video", "Plan").await?;
    let insert = json!({
        "op": "insert", "track_id": track, "at": "0/1",
        "source": { "media_id": media["media_id"], "start": "0/1", "duration": "4/1" },
    });
    success(&session.call("timeline_edit", insert).await?)?;
    Ok(())
}

/// La voix `said` posée à [`AT`] sur une piste audio neuve : son
/// `media_id` recopié de la réponse de la synthèse, sur [`LAID`] de sa
/// source.
async fn lay(session: &mut Session, said: &Value) -> TestResult {
    let track = track(session, "audio", "Voix").await?;
    let insert = json!({
        "op": "insert", "track_id": track, "at": AT,
        "source": { "media_id": said["media_id"], "start": "0/1", "duration": LAID },
    });
    success(&session.call("timeline_edit", insert).await?)?;
    Ok(())
}

/// Une piste neuve de nature `kind` ; rend son identifiant.
async fn track(session: &mut Session, kind: &str, name: &str) -> Result<Value, Box<dyn StdError>> {
    let added = json!({ "op": "add_track", "kind": kind, "name": name });
    let added = success(&session.call("timeline_edit", added).await?)?.clone();
    Ok(added["created_track_ids"][0].clone())
}

/// Rend la timeline dans `output` par `render_start`, et attend par
/// `render_status` qu'il soit fini.
///
/// # Errors
///
/// Un rendu `failed` ou `cancelled`, avec son objet entier ; au-delà de
/// [`RENDER_DEADLINE`], un rendu qui ne finit pas.
async fn render(session: &mut Session, output: &Path) -> TestResult {
    let start = json!({ "output": output.to_string_lossy(), "preset": "youtube_1080p" });
    let started = success(&session.call("render_start", start).await?)?.clone();
    let id = started["render_id"].clone();
    let deadline = Instant::now() + RENDER_DEADLINE;
    loop {
        let status = json!({ "render_id": id });
        let page = success(&session.call("render_status", status).await?)?.clone();
        let render = &page["renders"][0];
        match render["status"].as_str() {
            Some("done") => return Ok(()),
            Some("queued" | "running") if Instant::now() < deadline => {
                tokio::time::sleep(POLL).await;
            }
            _ => return Err(format!("rendu {id} : {render}").into()),
        }
    }
}

/// Le son du rendu, jugé fenêtre par fenêtre : la voix là où elle est
/// posée, le silence partout ailleurs, jusqu'à la fin du plan.
fn judged(windows: &[Window]) {
    let inside = |window: &&Window| {
        window.start_ms >= AT_MS + EDGE_MS
            && window.start_ms + WINDOW_MS <= AT_MS + LAID_MS - EDGE_MS
    };
    let outside = |window: &&Window| {
        window.start_ms + WINDOW_MS <= AT_MS - EDGE_MS
            || window.start_ms >= AT_MS + LAID_MS + EDGE_MS
    };
    // Comptés à la main : 4 s de rendu, le plan entier, en fenêtres de
    // 50 ms ; de 1 050 à 2 350 ms, puis de 0 à 900 et de 2 550 à 3 950 ms.
    // Un rendu tronqué ou une voix jugée sur aucune fenêtre ne prouveraient
    // rien, et changent ces comptes.
    assert_eq!(windows.len(), 80, "{windows:?}");
    assert_eq!(windows.iter().filter(inside).count(), 27, "{windows:?}");
    assert_eq!(
        windows.iter().filter(outside).count(),
        19 + 29,
        "{windows:?}"
    );
    let deaf: Vec<_> = windows
        .iter()
        .filter(inside)
        .filter(|window| window.tone < SOUND || window.tone < OVER_WITNESS * window.witness)
        .collect();
    assert!(deaf.is_empty(), "la voix ne s'entend pas : {deaf:?}");
    let noisy: Vec<_> = windows
        .iter()
        .filter(outside)
        .filter(|window| window.peak > QUIET)
        .collect();
    assert!(noisy.is_empty(), "du son hors de la voix : {noisy:?}");
}
