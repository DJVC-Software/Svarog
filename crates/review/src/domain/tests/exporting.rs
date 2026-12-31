//! L'export dans le modèle (SV-352, `domain/export.rs`) : son appel vole
//! hors de celui du bureau, son suivi part deux fois par seconde au plus,
//! et son arrêt part à la réponse de l'appel en vol, puis se suit jusqu'à
//! l'état final du rendu.

use std::env;
use std::error::Error as StdError;
use std::time::Duration;

use super::{TestResult, attached};
use crate::domain::{
    Call, Delivery, Edit, Exported, Launched, Order, Output, RenderId, Rendering, Report, Review,
    Sound,
};

/// L'export de l'épreuve, vers un fichier du dossier temporaire.
fn order() -> Result<Order, Box<dyn StdError>> {
    let file = env::temp_dir().join("export.mp4");
    Ok(Order {
        preset: "youtube_1080p".to_owned(),
        output: Output::typed(file.to_str().ok_or("chemin hors UTF-8")?)?,
        letterbox: false,
        sound: Sound::default(),
        cover: None,
    })
}

/// Le rendu que le serveur met en file.
fn id() -> RenderId {
    RenderId("7".to_owned())
}

/// La réponse de `render_start`.
fn started() -> Delivery {
    Delivery::Exported(Ok(Exported::Started(id(), Launched::default())))
}

/// La réponse d'un suivi ou d'un arrêt qui dit `report`.
fn reported(report: Report) -> Delivery {
    Delivery::Exported(Ok(Exported::Reported(report)))
}

/// Où en est l'export de `review`.
fn rendering(review: &Review) -> Rendering {
    review.export().rendering().clone()
}

/// Le critère du rythme : trois secondes d'images, une tous les
/// soixante-quatrièmes de seconde, chaque réponse arrivée à l'image qui
/// suit son départ ; `render_status` part cinq fois, deux par seconde au
/// plus, et le rendu se suit.
///
/// La mutation qu'elle tue, dans `domain/export/flight.rs` : le suivi
/// reparti dès la réponse, à chaque image.
#[test]
fn the_render_is_tracked_at_most_twice_a_second() -> TestResult {
    let mut review = attached()?;
    assert_eq!(review.launch(order()?), Some(Call::Export(order()?)));
    review.deliver(started())?;
    let (mut tracked, mut flying) = (0, false);
    for frame in 0..=192_u32 {
        if flying {
            review.deliver(reported(Report::Running(Some(42))))?;
        }
        let call = review.track(Duration::from_secs(u64::from(frame)) / 64);
        flying = call.is_some();
        if let Some(call) = call {
            assert_eq!(call, Call::Track(id()));
            tracked += 1;
        }
    }
    assert!(
        (5..=6).contains(&tracked),
        "{tracked} suivis en trois secondes"
    );
    Ok(())
}

/// Le critère de l'arrêt pendant le lancement : `Annuler` ne part pas tant
/// que `render_start` vole, et part à sa réponse, sur le rendu qu'elle
/// nomme.
///
/// La mutation qu'elle tue, dans `domain/export/flight.rs` : l'arrêt
/// demandé pendant un vol oublié à sa réponse.
#[test]
fn annuler_during_the_launch_leaves_with_its_answer() -> TestResult {
    let mut review = attached()?;
    assert!(review.launch(order()?).is_some());
    assert_eq!(review.halt(), None);
    assert_eq!(review.deliver(started())?, Some(Call::Halt(id())));
    assert_eq!(rendering(&review), Rendering::Halting);
    Ok(())
}

/// Un arrêt demandé pendant le lancement se montre aussitôt, sans attendre
/// la réponse de `render_start`, qui peut sonder ffmpeg plusieurs
/// secondes : le panneau dit l'arrêt et n'offre plus `Annuler`.
///
/// La mutation qu'elle tue, dans `domain/export/flight.rs` : l'arrêt
/// montré à la seule réponse du vol, le lancement restant dit pendant ce
/// temps.
#[test]
fn annuler_during_the_launch_is_shown_at_once() -> TestResult {
    let mut review = attached()?;
    assert!(review.launch(order()?).is_some());
    assert_eq!(review.halt(), None);
    assert_eq!(rendering(&review), Rendering::Halting);
    Ok(())
}

/// Un arrêt que `render_cancel` rend encore en cours se suit jusqu'à
/// l'état final du rendu, et le suivi s'arrête avec lui.
///
/// La mutation qu'elle tue, dans `domain/export/flight.rs` : le rendu en
/// cours qui efface l'arrêt demandé, le panneau rendant `Annuler` à un
/// rendu qui s'arrête.
#[test]
fn a_halt_answered_running_is_tracked_until_the_render_is_cancelled() -> TestResult {
    let mut review = attached()?;
    assert!(review.launch(order()?).is_some());
    review.deliver(started())?;
    assert_eq!(review.track(Duration::ZERO), None);
    assert_eq!(review.halt(), Some(Call::Halt(id())));
    review.deliver(reported(Report::Running(Some(50))))?;
    assert_eq!(rendering(&review), Rendering::Halting);
    assert_eq!(review.track(Duration::from_millis(100)), None);
    let tracked = review.track(Duration::from_millis(600));
    assert_eq!(tracked, Some(Call::Track(id())));
    review.deliver(reported(Report::Cancelled))?;
    assert_eq!(rendering(&review), Rendering::Cancelled);
    assert_eq!(review.track(Duration::from_secs(5)), None);
    assert_eq!(review.track_due(), None);
    Ok(())
}

/// Un export en vol ne retient pas le montage : un geste se propose
/// pendant que `render_start` attend sa réponse.
///
/// La mutation qu'elle tue, dans `domain/ask.rs` : le lancement tenu pour
/// l'appel du bureau.
#[test]
fn an_export_in_flight_does_not_hold_a_gesture() -> TestResult {
    let mut review = attached()?;
    assert!(review.launch(order()?).is_some());
    let undo = Edit::undo();
    assert_eq!(review.propose(undo.clone()), Some(Call::Write(undo)));
    Ok(())
}

/// Une réponse d'export qu'aucun appel d'export n'attend est rejetée, et
/// rien ne change.
///
/// La mutation qu'elle tue, dans `domain/export/flight.rs` : une réponse
/// prise sans appel en vol.
#[test]
fn an_export_answer_nothing_awaits_is_unsolicited() -> TestResult {
    let mut review = attached()?;
    assert!(review.deliver(started()).is_err());
    assert_eq!(rendering(&review), Rendering::Idle);
    Ok(())
}
