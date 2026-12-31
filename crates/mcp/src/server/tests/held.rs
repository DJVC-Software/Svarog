//! La garde du projet rend le verrou avant de réveiller les abonnés
//! (`server/held.rs`, SV-276) : ce que coûte le réveil ne s'ajoute pas au
//! temps où les autres appels attendent le projet.
//!
//! L'épreuve fait attendre le réveil : elle tient le registre des abonnés
//! sur un fil à elle, et le réveil le prend. Les prises du projet sont
//! faites en direct, sans session : chaque requête d'une session prend
//! aussi le registre, pour renouveler son bail, et attendrait avec lui.

use std::sync::mpsc::{self, Receiver, Sender};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use super::*;
use crate::testing::with_a_bare_cut;

/// Ce qu'une prise du projet attend avant que l'épreuve ne la tienne pour
/// retenue.
const STALL: Duration = Duration::from_secs(5);

/// Le registre de `server`, tenu sur un fil à lui jusqu'à la chute de ce
/// qui est rendu.
fn hold_registry(server: &SvarogServer) -> Result<Sender<()>, Box<dyn StdError>> {
    let (taken, held) = mpsc::channel();
    let (release, released) = mpsc::channel::<()>();
    let holder = server.clone();
    thread::spawn(move || {
        let _registry = holder.registry();
        // L'épreuve attend ce signal ; partie, elle ne tient plus rien.
        let _ = taken.send(());
        // Rendu quand l'émetteur tombe : `recv` rend alors une erreur.
        let _ = released.recv();
    });
    held.recv_timeout(STALL)?;
    Ok(release)
}

/// Une prise du projet sur un fil à elle, qui le dit dès qu'elle l'a.
fn probe(server: &SvarogServer) -> (Receiver<()>, JoinHandle<()>) {
    let (taken, probed) = mpsc::channel();
    let server = server.clone();
    let thread = thread::spawn(move || {
        let held = server.project();
        if held.is_ok() {
            // L'épreuve a pu conclure sans elle : personne à prévenir.
            let _ = taken.send(());
        }
    });
    (probed, thread)
}

/// L'épreuve tient le registre ; une prise du projet ferme le projet, qui
/// change ce que le service sert, puis le rend, et son réveil attend le
/// registre. Pendant qu'il attend, une autre prise du projet aboutit. Le
/// registre rendu, le réveil passe.
///
/// Tue, mutation jouée : l'ordre des champs de `Held` inversé, si bien
/// que le réveil se fait sous le verrou du projet et que la seconde prise
/// attend le registre avec lui.
#[test]
fn a_wake_waiting_for_the_registry_keeps_nobody_out_of_the_project() -> TestResult {
    let workspace = Workspace::new()?;
    let path = workspace.path().join("coupe.svarog");
    with_a_bare_cut(&path)?;
    let server = testing::server(workspace.path())?;
    let mut opening = server.project().map_err(|failure| format!("{failure:?}"))?;
    opening.open(&path, &[])?;
    drop(opening);
    let registry = hold_registry(&server)?;
    let (closed, closing) = mpsc::channel();
    let writer = server.clone();
    let write = thread::spawn(move || {
        let Ok(mut held) = writer.project() else {
            return;
        };
        held.close();
        let _ = closed.send(());
    });
    closing.recv_timeout(STALL)?;
    let (probed, probing) = probe(&server);
    let taken = probed.recv_timeout(STALL).is_ok();
    let waiting = !write.is_finished();
    drop(registry);
    write.join().map_err(|_| "fil de l'écriture perdu")?;
    probing.join().map_err(|_| "fil de la prise perdu")?;
    assert!(
        taken,
        "le projet est resté pris pendant que le réveil attendait"
    );
    assert!(waiting, "le réveil n'a pas attendu le registre");
    Ok(())
}
