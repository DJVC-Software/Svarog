//! La coupe de toutes les pistes, d'une touche, sur la fenêtre jointe au
//! serveur partagé (SV-344) : un seul `split_all`, qu'une annulation de
//! l'agent défait en un pas (SV-274), et aucun quand la coupe gagnerait,
//! par un lien, une piste verrouillée.
//!
//! Le projet est celui de `montage.rs`, ses abscisses celles de `hand.rs` :
//! un clic dans la règle à 60 pixels pose la tête de lecture en 3/2 s, que
//! plan1 sur V1 et la voix traversent, et ni plan2 ni plan3.

use egui::{Key, Modifiers, pos2};
use serde_json::json;

use super::hand::{answered, count, on, press, quiet, rect, release};
use super::montage::rewrite;
use super::shared::{Shared, TOOLS, open, pages};
use super::shared_seen::shown_as_read;
use super::shown::Shown;
use super::written::{self, rows};
use super::{Bounded, Site, TestResult, montage};

/// La tête de lecture posée en 3/2 s d'un clic dans la règle, puis
/// COMMAND+MAJ+B.
fn command_shift_b_at_60(shown: &mut Shown) -> TestResult {
    let ruler = rect(shown, "00:00:00.000")?.center().y;
    let tick = pos2(on(shown, "V1", 60.0)?.x, ruler);
    press(shown, tick, &[]);
    release(shown, tick);
    let all = Modifiers::COMMAND | Modifiers::SHIFT;
    shown.harness.key_press_modifiers(all, Key::B);
    shown.harness.step();
    Ok(())
}

/// Plan3 choisi d'un clic, puis COMMAND+MAJ+B la tête de lecture en
/// 3/2 s, et la réponse de son écriture.
fn cut_every_track_at_60(shown: &mut Shown) -> TestResult {
    let plan3 = on(shown, "V1", 300.0)?;
    press(shown, plan3, &[]);
    release(shown, plan3);
    command_shift_b_at_60(shown)?;
    answered(shown)
}

/// Plan1 et la voix liés, puis Voix verrouillée, dans le fichier du
/// projet fermé.
fn link_plan1_to_the_locked_voice(site: &Site) -> TestResult {
    rewrite(&site.project(), |timeline| {
        let first = |name: &str| {
            let track = timeline.tracks().iter().find(|track| track.name == name)?;
            Some((track.id(), track.clips().values().next()?.id))
        };
        let (_, plan1) = first("V1").ok_or("plan1 absent")?;
        let (voix, voice) = first("Voix").ok_or("voix absente")?;
        timeline.link(&[plan1, voice])?;
        timeline.track_mut(voix).ok_or("Voix absente")?.locked = true;
        Ok(())
    })
}

/// LE CRITÈRE, sur le vrai serveur partagé : plan3 choisi d'un clic, la
/// tête de lecture posée en 3/2 s, COMMAND+MAJ+B émet un seul
/// `timeline_edit`, et l'agent relit plan1 et la voix coupés en 3/2 s, ce
/// que la vue montre. Un `timeline_undo` de l'agent défait le geste en un
/// pas : `undone` à `["split_all"]`, le rang revenu à celui d'avant, chaque
/// piste relue comme avant la coupe ; la fenêtre, notifiée, le montre.
///
/// Les mutations qu'elle tue, dans `crates/review/src/window/` : la coupe
/// du clip choisi lue avant celle de toutes les pistes (`timeline.rs`),
/// qui prend la touche et ne coupe rien, la tête de lecture hors de plan3 ;
/// la touche jamais lue (`grip.rs`).
#[test]
fn command_shift_b_cuts_every_track_in_one_split_all_that_one_undo_takes_back() -> TestResult {
    let site = Site::new("partage-coupe")?;
    if !montage::write(&site, "command_shift_b_cuts_every_track")? {
        return Ok(());
    }
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    let (timeline, media) = pages(&mut agent)?;
    let before = written::of_pages(&timeline, &media)?;
    let rank = timeline.first().ok_or("aucune page")?["history_position"].clone();
    cut_every_track_at_60(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(shared.received(&TOOLS), [1, 1, 0, 0]);
    let (timeline, media) = pages(&mut agent)?;
    let cut = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/2"],
        ["V1", "plan1.mp4", "3/2", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "6/1", "9/1"],
        ["Voix", "voix.wav", "1/1", "3/2"],
        ["Voix", "voix.wav", "3/2", "11/1"],
    ]);
    assert_eq!(written::of_pages(&timeline, &media)?.clips, cut);
    shown_as_read(&shown, &mut agent)?;

    let undone = agent.done("timeline_undo", &json!({}))?;
    assert_eq!(undone["undone"], json!(["split_all"]), "{undone}");
    let (timeline, media) = pages(&mut agent)?;
    let first = timeline.first().ok_or("aucune page")?;
    assert_eq!(first["history_position"], rank, "{first}");
    assert_eq!(written::of_pages(&timeline, &media)?, before);
    shown.until(|shown| count(shown, "plan1.mp4") == 1)?;
    shown_as_read(&shown, &mut agent)?;
    Ok(())
}

/// Plan1 lié à la voix, Voix verrouillée, dans le fichier : la tête de
/// lecture en 3/2 s traverse plan1, dont la coupe gagnerait la voix sur sa
/// piste verrouillée, le serveur la propageant à chaque membre sans juger
/// son verrou (Écarts de SV-274). COMMAND+MAJ+B n'émet rien, et l'agent
/// relit chaque page telle qu'avant, rang compris ; la vue la montre.
///
/// La mutation qu'elle tue, dans `crates/review/src/domain/edit.rs` : les
/// clips traversés jamais pris, où le `split_all` part, et la voix est
/// coupée en 3/2 s sur Voix verrouillée.
#[test]
fn command_shift_b_sends_nothing_when_the_cut_reaches_a_locked_member() -> TestResult {
    let site = Site::new("partage-coupe-verrou")?;
    if !montage::write(&site, "command_shift_b_sends_nothing_when_the_cut_reaches")? {
        return Ok(());
    }
    link_plan1_to_the_locked_voice(&site)?;
    let shared = Shared::start(&site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, &site)?;
    let runtime = Bounded::new()?;
    let mut shown = shared.window(&runtime, None, Some(site.project()))?;
    shown.until_shown("Voix")?;
    let before = pages(&mut agent)?;
    command_shift_b_at_60(&mut shown)?;
    assert!(quiet(&shown), "la coupe est partie");
    assert_eq!(shared.received(&TOOLS), [1, 0, 0, 0]);
    assert_eq!(pages(&mut agent)?, before);
    shown_as_read(&shown, &mut agent)?;
    Ok(())
}
