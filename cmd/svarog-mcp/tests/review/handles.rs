//! Les poignées de la vue timeline (SV-242) menées à la souris sur la
//! fenêtre attachée au vrai `svarog-mcp`, sur le projet de test de
//! `montage.rs` : ce que le serveur écrit d'un geste, relu par une seconde
//! session, et ce que le journal du serveur de la fenêtre compte quand un
//! geste ne doit rien écrire.
//!
//! Les abscisses sont celles de `hand.rs` : plan3 sur [240, 360) pixels,
//! la voix sur [40, 440), 12 pixels faisant 7/24 s une fois aimantés.

use std::fs;

use egui::{Key, vec2};
use svarog_timeline::Timecode;

use super::drawing;
use super::hand::{self, answered, counted, on, press, quiet, release, span};
use super::montage::{self, rewrite};
use super::shown::Shown;
use super::written::{self, rows};
use super::{Bounded, Site, TestResult, oracle};

/// Ce que le journal compte, dans cet ordre.
const TOOLS: [&str; 4] = [
    "project_open",
    "timeline_edit",
    "project_save",
    "project_close",
];

/// Plan3 tiré de 12 pixels depuis son milieu, puis relâché.
pub fn drag_plan3(shown: &mut Shown) -> TestResult {
    let from = on(shown, "V1", 300.0)?;
    press(shown, from, &[4.0, 8.0, 12.0]);
    release(shown, from + vec2(12.0, 0.0));
    Ok(())
}

/// Plan3 et la voix liés dans le fichier du projet fermé : aucun outil
/// publié ne lie deux clips.
pub fn link_plan3_to_the_voice(site: &Site) -> TestResult {
    rewrite(&site.project(), |timeline| {
        let at = |name: &str, position: Timecode| {
            let track = timeline.tracks().iter().find(|track| track.name == name);
            track
                .and_then(|track| track.clips().get(&position))
                .map(|clip| clip.id)
        };
        let plan3 = at("V1", Timecode::new(6, 1)?).ok_or("plan3 absent")?;
        let voice = at("Voix", Timecode::new(1, 1)?).ok_or("voix absente")?;
        timeline.link(&[plan3, voice])?;
        Ok(())
    })
}

/// Le critère : un glissé de 12 pixels écrit un seul `move`, au `at`
/// aimanté ; une seconde session relit plan3 en 151/24 et le fondu de sa
/// coupe d'entrée retiré, et ce que la vue montre ensuite est, champ pour
/// champ, ce qu'elle relit. L'oracle est le serveur, jamais la scène de la
/// fenêtre.
///
/// Les mutations qu'elle tue : la scène relue jamais mise à la place de
/// l'ancienne (`domain/desk.rs`), où la vue montre plan3 en 6 s et le fondu
/// que le serveur a retiré ; l'instant brut émis, 63/10, que le serveur
/// refuse en `off_frame`, et rien n'est sauvé (`domain/grip/reach.rs`).
/// L'aperçu gardé après la réponse ne la fait pas tomber : plan3 y est là où
/// le serveur le relit. `concurrent.rs` le voit, sur un geste refusé.
#[test]
fn a_twelve_pixel_drag_is_read_back_at_151_24_and_the_view_is_the_servers() -> TestResult {
    let site = Site::new("douze")?;
    if !montage::write(&site, "a_twelve_pixel_drag_is_read_back_at_151_24")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = counted(&site, &runtime)?;
    shown.until_shown("Voix")?;
    drag_plan3(&mut shown)?;
    answered(&mut shown)?;
    assert!(quiet(&shown), "une réponse de trop");
    assert_eq!(hand::received(&site, &TOOLS)?, [2, 1, 1, 2]);
    let written = written::read(&site)?;
    let v1 = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "151/24", "223/24"],
        ["Voix", "voix.wav", "1/1", "11/1"],
    ]);
    assert_eq!(written.clips, v1);
    assert_eq!(written.fades, rows(&[["V1", "3/1", "1/2"]]));
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    Ok(())
}

/// Plan3 et la voix liés dans le fichier : pendant le glissé, l'aperçu
/// montre la voix décalée du même écart sur sa piste ; au relâchement, le
/// serveur la déplace avec plan3, et une seconde session la relit en
/// 31/24, 1 s + 7/24 s.
///
/// La mutation qu'elle tue : le groupe de liens jamais lu dans les pages du
/// serveur (`domain/scene/page.rs`, `link` toujours nul), où l'aperçu
/// laisse la voix en 1 s quand le serveur la déplace.
#[test]
fn a_voice_linked_to_plan3_follows_it_and_is_read_back_at_31_24() -> TestResult {
    let site = Site::new("lien")?;
    if !montage::write(&site, "a_voice_linked_to_plan3_follows_it")? {
        return Ok(());
    }
    link_plan3_to_the_voice(&site)?;
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[4.0, 8.0, 12.0]);
    let (voice, _) = span(&shown, "voix.wav")?;
    assert!((voice - 51.667).abs() < 0.01, "{voice}");
    release(&mut shown, from + vec2(12.0, 0.0));
    answered(&mut shown)?;
    let written = written::read(&site)?;
    let moved = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "151/24", "223/24"],
        ["Voix", "voix.wav", "31/24", "271/24"],
    ]);
    assert_eq!(written.clips, moved);
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    Ok(())
}

/// Le critère : un glissé abandonné par Échap n'émet aucun appel. Le
/// critère veut aussi `history_position` inchangé, relu d'une autre
/// session ; `timeline_inspect` ne le publie pas avant SV-269, et la
/// session de la fenêtre est fermée, son historique oublié. Ce qui en
/// tient lieu : aucun `timeline_edit` au journal du serveur de la
/// fenêtre, la seule ouverture étant celle de l'attache, et le fichier
/// identique à l'octet près.
///
/// La mutation qu'elle tue, dans `window/grip.rs` : Échap jamais lu, et le
/// relâchement qui écrit le `move`.
#[test]
fn escape_sends_nothing_and_leaves_the_file_byte_for_byte() -> TestResult {
    let site = Site::new("echap")?;
    if !montage::write(&site, "escape_sends_nothing")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = counted(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let before = fs::read(site.project())?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    assert_eq!(span(&shown, "plan3.mp4")?, (280.0, 400.0));
    shown.harness.key_press(Key::Escape);
    shown.harness.step();
    release(&mut shown, from + vec2(40.0, 0.0));
    assert!(quiet(&shown), "une réponse après Échap");
    assert_eq!(hand::received(&site, &TOOLS)?, [1, 0, 0, 1]);
    assert_eq!(fs::read(site.project())?, before);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    Ok(())
}

/// Le critère : V1 verrouillée dans le fichier, un glissé de plan3 n'émet
/// aucun appel, et rien ne bouge à l'écran. Le verrou est lu dans la page
/// que le serveur rend, `locked` du résumé de la piste, et la vue le dit
/// sous le nom de V1, comme une seconde session le relit.
///
/// Les mutations qu'elle tue : `locked` jamais lu dans les pages
/// (`domain/scene/page.rs`), où le `move` part et se fait refuser en
/// `track_locked` ; le verrou jamais dit (`window/lanes.rs`).
#[test]
fn a_drag_on_v1_locked_in_the_file_sends_nothing() -> TestResult {
    let site = Site::new("verrou")?;
    if !montage::write(&site, "a_drag_on_v1_locked_in_the_file")? {
        return Ok(());
    }
    rewrite(&site.project(), |timeline| {
        let v1 = timeline.tracks().iter().find(|track| track.name == "V1");
        let v1 = v1.ok_or("V1 absente")?.id();
        timeline.track_mut(v1).ok_or("V1 absente")?.locked = true;
        Ok(())
    })?;
    let runtime = Bounded::new()?;
    let mut shown = counted(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let before = fs::read(site.project())?;
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    assert_eq!(span(&shown, "plan3.mp4")?, (240.0, 360.0));
    release(&mut shown, from + vec2(40.0, 0.0));
    assert!(quiet(&shown), "une réponse après le relâchement");
    assert_eq!(hand::received(&site, &TOOLS)?, [1, 0, 0, 1]);
    assert_eq!(fs::read(site.project())?, before);
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.lanes.first().map(|lane| lane.locked), Some(true));
    assert_eq!(drawn.rounded(), oracle::read(&site)?.rounded());
    Ok(())
}
