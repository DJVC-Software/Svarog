//! Ce qu'une épreuve sur le serveur partagé attend de la fenêtre (SV-351,
//! SV-350) : une image par réveil, jusqu'à ce que la fenêtre montre ce
//! qu'elle doit montrer ou que son appel en vol soit répondu, aussi
//! longtemps que le client attend une image ; puis, avant que l'épreuve ne
//! tue le serveur, chaque image demandée rendue au moniteur.

use std::time::{Duration, Instant};

use svarog_review::Phase;

use super::TestResult;
use super::shared::Shared;
use super::shown::{FRAME, Shown};

/// Ce qu'une épreuve attend la réponse d'un appel de la fenêtre : ce que
/// le client accorde à une image (`FRAME_PATIENCE`, `client.rs` de
/// `svarog-review`). Une écriture part après l'image en vol, que le serveur
/// rend en plusieurs secondes sur un poste chargé : la patience du harnais,
/// dix secondes, ne la couvre pas.
const RENDER: Duration = Duration::from_secs(60);

/// Vrai tant qu'un appel du bureau de la fenêtre est en vol.
pub fn busy(shown: &Shown) -> bool {
    let Some(window) = shown.harness.state().as_ref() else {
        return false;
    };
    matches!(window.review().phase(), Phase::Attached(desk) if desk.busy())
}

/// Les images que le moniteur de la fenêtre a reçues.
fn shots(shown: &Shown) -> u64 {
    let Some(window) = shown.harness.state().as_ref() else {
        return 0;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return 0;
    };
    desk.monitor().shot().map_or(0, |(_, rank)| rank)
}

/// Une image par réveil, et au plus une image de temps entre deux,
/// jusqu'à ce que `done` soit vrai de la fenêtre, comme [`Shown::until`],
/// mais [`RENDER`] au plus.
pub fn patiently(shown: &mut Shown, done: impl Fn(&Shown) -> bool) -> TestResult {
    let deadline = Instant::now() + RENDER;
    loop {
        shown.harness.step();
        if done(shown) {
            return Ok(());
        }
        if Instant::now() > deadline {
            return Err(format!("jamais vu : {:?}", shown.harness.root()).into());
        }
        // Un réveil, ou l'image suivante au bout d'une image : l'un et
        // l'autre font jouer une image de plus.
        let _ = shown.rings.recv_timeout(Duration::from_secs_f32(FRAME));
    }
}

/// Chaque `preview` que le serveur a reçue rendue au moniteur : aucun
/// rendu ne reste en vol quand l'épreuve tue le serveur, dont le ffmpeg
/// survivrait à son parent.
pub fn rendered(shared: &Shared, shown: &mut Shown) -> TestResult {
    patiently(shown, |shown| {
        let asked = shared.received(&["preview"]);
        asked
            .first()
            .is_some_and(|asked| *asked as u64 == shots(shown))
    })
}

/// Les images où l'appel que la fenêtre vient de faire partir revient.
pub fn answered(shown: &mut Shown) -> TestResult {
    patiently(shown, |shown| !busy(shown))
}
