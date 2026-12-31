//! Un geste de la fenêtre jointe au serveur partagé (SV-240, ADR 0016) :
//! un seul `timeline_edit`, dans la session de la fenêtre, sur le projet
//! que l'agent a ouvert, sans l'ouvrir, le sauvegarder ni le fermer ; relu
//! par une seconde session de l'agent.
//!
//! Le projet et le geste sont ceux de `handles.rs` : plan3 tiré de
//! 12 pixels, posé en 151/24, le fondu de sa coupe d'entrée retiré.

use super::drawing;
use super::hand::{answered, quiet};
use super::handles::drag_plan3;
use super::shared::{Shared, TOOLS, open, pages};
use super::written::{self, rows};
use super::{Bounded, Site, TestResult, montage, oracle};

/// Le critère : le geste de la fenêtre écrit, et une seconde session de
/// l'agent relit plan3 en 151/24 et le seul fondu de 3 s ; la vue montre
/// ensuite, champ pour champ, ce que cette session lit. Le journal du
/// serveur ne compte que l'ouverture de l'agent et le `timeline_edit` du
/// geste : la fenêtre n'a rien ouvert, rien sauvegardé, rien fermé.
///
/// Les mutations qu'elle tue, dans `crates/review/src/client/shared.rs` :
/// une écriture partagée qui sauvegarde après l'opération, et le journal
/// compte un `project_save` ; une écriture partagée qui relit avant
/// d'opérer, et la vue montre plan3 en 6 s et le fondu que le serveur a
/// retiré.
#[test]
fn a_gesture_of_the_window_is_read_back_by_a_second_agent_session() -> TestResult {
    let site = Site::new("partage-geste")?;
    if !montage::write(&site, "a_gesture_of_the_window_is_read_back")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    drag_plan3(&mut shown)?;
    answered(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");

    let (timeline, media) = pages(&mut shared.agent()?)?;
    let written = written::of_pages(&timeline, &media)?;
    let moved = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "151/24", "223/24"],
        ["Voix", "voix.wav", "1/1", "11/1"],
    ]);
    assert_eq!(written.clips, moved);
    assert_eq!(written.fades, rows(&[["V1", "3/1", "1/2"]]));
    let drawn = drawing::of_window(&shown.harness)?;
    let read = oracle::drawing(&timeline, &media)?;
    assert_eq!(drawn.rounded(), read.rounded());
    assert_eq!(shared.received(&TOOLS), [1, 1, 0, 0]);
    Ok(())
}
