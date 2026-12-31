//! Une image se rend hors du verrou du projet (SV-149) : pendant qu'une
//! session attend la sienne, l'appel d'une autre session aboutit.
//!
//! Sur le serveur partagé (ADR 0016), la fenêtre de montage demande des
//! images pendant que l'agent travaille. Une image coûte des centaines de
//! millisecondes ; rendue sous le verrou du projet, chacune retiendrait
//! tous les appels de l'agent jusqu'à sa fin.
//!
//! **La mesure se cale sur le poste.** Une seconde image, moteur déjà bâti,
//! dit combien une image coûte ici ; l'appel de l'autre session part au
//! tiers de ce temps après la demande d'image, et c'est **sa propre
//! attente** qui se juge. Hors du verrou, il rend en quelques
//! millisecondes ; sous le verrou, il attend la fin du rendu, soit les deux
//! tiers restants d'une image. Comparer les deux instants d'arrivée ne
//! suffisait pas : sous le verrou, l'appel rend dès que le rendu le lâche,
//! à quelques millisecondes de l'image, et il gagnait la course — la
//! mutation passait.
//!
//! La source est la 1080p de `just fixtures`, regardée à 9 s en `large` :
//! sa seule image clé est à 0 s, et chaque image en décode 225 trames,
//! assez pour durer. La 4K durerait plus, mais son import encode un proxy,
//! des secondes de plus avant même la première image sur un poste chargé.

use std::fs;
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use serde_json::{Value, json};

use crate::served::{Served, site};
use crate::session::Session;
use crate::{Outcome, TestResult};

/// La fixture 1080p de `just fixtures` : dix secondes, une image clé à 0 s.
const FIXTURE: &str = "testsrc-1080p-10s.mp4";

/// La fixture recopiée sous `root`, ou `None` si elle manque et que
/// l'épreuve peut ne pas être jouée.
#[expect(
    clippy::print_stderr,
    reason = "une épreuve non jouée se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn fixture(root: &Path) -> Outcome<Option<PathBuf>> {
    let source = std::env::var_os("FIXTURES_DIR")
        .map_or_else(
            || Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/fixtures"),
            PathBuf::from,
        )
        .join(FIXTURE);
    if !source.is_file() {
        let said = format!("{} absent, lancer `just fixtures`", source.display());
        if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
            return Err(said.into());
        }
        eprintln!("{said} ; non joué");
        return Ok(None);
    }
    let copy = root.join(FIXTURE);
    fs::copy(&source, &copy)?;
    Ok(Some(copy))
}

/// Un projet sous `root`, la fixture `media` posée de 0 à 10 s sur une
/// piste vidéo, par `session`.
fn montage(session: &mut Session, root: &Path, media: &Path) -> Outcome<()> {
    session.done(
        "project_new",
        &json!({
            "path": root.join("apercu.svarog").to_string_lossy(),
            "name": "Aperçu",
            "frame_rate": "25/1",
            "resolution": { "width": 1920, "height": 1080 },
        }),
    )?;
    let media = session.done("media_import", &json!({ "path": media.to_string_lossy() }))?;
    let added = session.done(
        "timeline_edit",
        &json!({ "op": "add_track", "kind": "video", "name": "V1" }),
    )?;
    let source = json!({ "media_id": media["media_id"], "start": "0/1", "duration": "10/1" });
    let track = &added["created_track_ids"][0];
    let insert = json!({ "op": "insert", "track_id": track, "at": "0/1", "source": source });
    session.done("timeline_edit", &insert)?;
    Ok(())
}

/// Le temps d'une image demandée par `session`, de l'envoi à la réponse.
fn timed(session: &mut Session, ask: &Value) -> Outcome<Duration> {
    let started = Instant::now();
    session.done("preview", ask)?;
    Ok(started.elapsed())
}

/// LE CRITÈRE : pendant qu'une session attend son image, un
/// `timeline_inspect` d'une autre session — qui prend le verrou du
/// projet — aboutit sans l'attendre.
///
/// L'attente et le coût d'une image se disent sur stderr à chaque
/// exécution, et non au seul échec : `--no-capture` les donne, et c'est
/// ainsi que le journal des tickets les relève.
///
/// Mutation qui la fait tomber : l'image rendue sous la garde du projet
/// (`tools/preview.rs`) ; l'autre session attend alors la fin du rendu.
#[test]
#[expect(
    clippy::print_stderr,
    reason = "la mesure se dit au lecteur du journal de test, qui n'a que stderr"
)]
fn a_call_from_another_session_completes_while_an_image_renders() -> TestResult {
    let root = site("apercu")?;
    let Some(media) = fixture(&root)? else {
        return Ok(());
    };
    let served = Served::start(&root, &[])?;
    let mut agent = served.session()?;
    let mut window = served.session()?;
    montage(&mut agent, &root, &media)?;
    let ask = json!({ "op": "frame", "at": "9/1", "size": "large" });
    // La première image bâtit le moteur ; la seconde dit ce qu'une image
    // coûte sur ce poste.
    timed(&mut agent, &ask)?;
    let cost = timed(&mut agent, &ask)?;
    let rendering = thread::spawn(move || {
        agent
            .done("preview", &ask)
            .map(drop)
            .map_err(|error| error.to_string())
    });
    thread::sleep(cost / 3);
    let asked = Instant::now();
    window.done("timeline_inspect", &json!({}))?;
    let waited = asked.elapsed();
    rendering
        .join()
        .map_err(|_| "le fil de l'image a paniqué")??;
    eprintln!("preview : timeline_inspect a attendu {waited:?} pendant une image de {cost:?}");
    assert!(
        waited < cost / 3,
        "timeline_inspect a attendu {waited:?} pendant une image qui en coûte {cost:?} : \
         il attendait le verrou que l'image tenait"
    );
    drop(served);
    let _ = fs::remove_dir_all(&root);
    Ok(())
}
