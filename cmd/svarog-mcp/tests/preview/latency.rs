//! La latence de `preview` contre le binaire, mesurée et consignée
//! (SV-149) : la première image d'un serveur, qui bâtit son moteur —
//! ffmpeg cherché, le poste sondé, ses polices lues —, puis les suivantes,
//! qui ne paient que la trame et son image. Chaque appel rend : il n'y a
//! pas de cache de trames (SV-181).
//!
//! **Le port se mesure comme l'outil**, dans la même exécution, le serveur
//! arrêté : la même trame rendue puis encodée hors du serveur, un premier
//! appel puis autant d'appels suivants que l'outil en a eu. Seuls les
//! suivants se comparent à ceux de l'outil : un premier appel paie ce que
//! le premier appel d'un processus paie, et c'est ce qui rendait la
//! comparaison d'un seul appel du port à cinq de l'outil sans objet.
//!
//! Une ligne par mesure dans `perf/mcp-preview.log` du répertoire cible :
//! opération, profil, ms. Rien n'est asserté sur une durée — un seuil
//! serait une épreuve instable, le poste dérivant d'une session à l'autre
//! (`docs/perf/render.md`) ; procédure et table : `docs/perf/mcp.md`.

use std::fs::{self, OpenOptions};
use std::io::Write;
use std::path::Path;
use std::time::{Duration, Instant};

use serde_json::{Value, json};
use svarog_project::Project;
use svarog_timeline::Timecode;

use crate::agent::{Agent, Outcome};
use crate::client::TestResult;
use crate::machine::{CEILING, Machine, fixture, loaded, machine};
use crate::{FIXTURE, test_dir};

/// Les appels qui suivent le premier, chacun mesuré, à l'outil comme au
/// port.
const WARM: usize = 5;

/// Le nom de ce test est cité par la procédure de mesure de
/// `docs/perf/mcp.md` : `cargo nextest` refuse un filtre qui ne désigne
/// rien. Le renommer, c'est la mettre à jour dans le même commit.
#[test]
fn the_latency_of_a_preview_is_measured_and_recorded() -> TestResult {
    let Some(machine) = machine("preview_latency")? else {
        return Ok(());
    };
    let dir = test_dir("latence")?;
    let media = fixture(FIXTURE, &dir)?;
    let mut agent = Agent::start(&dir)?;
    agent.montage(&dir, &media, 10)?;
    // À 9 s : la fixture n'a qu'une image clé, à 0 s, et c'est l'instant
    // que `docs/perf/render.md` mesure déjà au port.
    let ask = json!({ "op": "frame", "at": "9/1" });
    let mut measured = vec![("cold", called(&mut agent, &ask)?)];
    for _ in 0..WARM {
        measured.push(("warm", called(&mut agent, &ask)?));
    }
    agent.done("project_save", &json!({}))?;
    agent.end()?;
    let project = loaded(&dir.join("apercu.svarog"))?;
    let [rendered, encoded] = ported(&machine, &project)?;
    measured.push(("port_first", rendered + encoded));
    for _ in 0..WARM {
        let [rendered, encoded] = ported(&machine, &project)?;
        measured.push(("render_frame", rendered));
        measured.push(("encode", encoded));
    }
    recorded(&measured)?;
    let _ = fs::remove_dir_all(&dir);
    Ok(())
}

/// Le temps d'un appel de `preview`, de l'envoi à la réponse lue, image
/// comprise.
fn called(agent: &mut Agent, ask: &Value) -> Outcome<Duration> {
    let started = Instant::now();
    let image = agent.preview(ask)?;
    let elapsed = started.elapsed();
    if image.bytes.is_empty() {
        return Err("image vide".into());
    }
    Ok(elapsed)
}

/// Le temps du port seul pour la trame que l'outil rend : la trame de
/// `project` à 9 s en 480 pixels de large, puis son image sous le plafond.
fn ported(machine: &Machine, project: &Project) -> Outcome<[Duration; 2]> {
    let started = Instant::now();
    let frame = machine.rendered(project, Timecode::new(9, 1)?, 480)?;
    let rendered = started.elapsed();
    let started = Instant::now();
    let image = machine.encoded(&frame, CEILING)?;
    let encoded = started.elapsed();
    if image.bytes.is_empty() {
        return Err("l'encodeur seul n'a rien rendu".into());
    }
    Ok([rendered, encoded])
}

/// Une ligne par mesure : opération, profil, ms.
fn recorded(measured: &[(&str, Duration)]) -> Outcome<()> {
    // `CARGO_TARGET_TMPDIR` est `<cible>/tmp`, quel que soit
    // `CARGO_TARGET_DIR` ; le journal va dans `<cible>/perf`.
    let dir = Path::new(env!("CARGO_TARGET_TMPDIR"))
        .parent()
        .ok_or("répertoire cible sans parent")?
        .join("perf");
    fs::create_dir_all(&dir)?;
    let mut log = OpenOptions::new()
        .create(true)
        .append(true)
        .open(dir.join("mcp-preview.log"))?;
    let profile = if cfg!(debug_assertions) {
        "dev"
    } else {
        "release"
    };
    for (what, elapsed) in measured {
        writeln!(log, "{what}\t{profile}\t{} ms", elapsed.as_millis())?;
        eprintln!("preview : {what} en {} ms ({profile})", elapsed.as_millis());
    }
    Ok(())
}
