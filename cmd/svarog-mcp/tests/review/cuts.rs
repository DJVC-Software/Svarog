//! Les poignées qui rognent, coupent et posent un fondu (SV-242), et le
//! fondu que le menu du clic droit retire et que Ctrl+T repose (SV-400),
//! sur la fenêtre attachée au vrai `svarog-mcp`, sur le projet de test de
//! `montage.rs` : chaque geste écrit, puis ce que la vue montre est,
//! champ pour champ, ce qu'une seconde session relit (`oracle.rs`), et
//! cette relecture est jugée en littéraux.
//!
//! Les abscisses sont celles de `hand.rs`. Chaque geste part de la scène
//! que le serveur a rendue après le précédent : c'est sur elle que la
//! garde de l'écriture suivante est calculée.

use egui::{Event, Key, Modifiers, PointerButton, Pos2, pos2, vec2};
use egui_kittest::kittest::Queryable;

use super::drawing;
use super::hand::{answered, on, press, rect, release};
use super::montage;
use super::shown::Shown;
use super::written::{self, rows};
use super::{Bounded, Site, TestResult, oracle};

/// Ce que la vue montre est ce qu'une seconde session relit du projet de
/// `site`, champ pour champ : l'oracle est le serveur, jamais la scène de
/// la fenêtre.
fn shown_as_read(shown: &Shown, site: &Site) -> TestResult {
    let drawn = drawing::of_window(&shown.harness)?;
    assert_eq!(drawn.rounded(), oracle::read(site)?.rounded());
    Ok(())
}

/// Un appui à cinq pixels du bord d'entrée de plan3, du côté de plan3 et
/// hors de la zone de roll de sa coupe avec plan2 (SV-482), tiré de 12
/// pixels vers la droite, puis un appui à un pixel de son bord de sortie, tiré de 12
/// pixels vers la gauche : deux rognages `plain` de 7/24 s. Le premier
/// emporte le fondu de la coupe de 6 s, qui n'est plus une coupe ; plan3
/// est relu sur [151/24, 209/24). Après chaque geste, la vue est ce que le
/// serveur relit.
///
/// Les mutations qu'elle tue : dans `client/write/request.rs`, les deux
/// bords confondus sur le fil, chaque rognage écrit sur la borne de
/// sortie ; dans `domain/desk.rs`, la scène relue jamais mise à la place
/// de l'ancienne, plan3 resté en [6, 9) à l'écran.
#[test]
fn both_edges_of_plan3_trimmed_are_read_back_at_whole_frames() -> TestResult {
    let site = Site::new("rognage")?;
    if !montage::write(&site, "both_edges_of_plan3_trimmed")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let entry = on(&shown, "V1", 245.0)?;
    press(&mut shown, entry, &[6.0, 12.0]);
    release(&mut shown, entry + vec2(12.0, 0.0));
    answered(&mut shown)?;
    shown_as_read(&shown, &site)?;
    let exit = on(&shown, "V1", 359.0)?;
    press(&mut shown, exit, &[-6.0, -12.0]);
    release(&mut shown, exit + vec2(-12.0, 0.0));
    answered(&mut shown)?;
    shown_as_read(&shown, &site)?;
    let written = written::read(&site)?;
    let trimmed = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "151/24", "209/24"],
        ["Voix", "voix.wav", "1/1", "11/1"],
    ]);
    assert_eq!(written.clips, trimmed);
    assert_eq!(written.fades, rows(&[["V1", "3/1", "1/2"]]));
    Ok(())
}

/// Un clic choisit plan1, un clic dans la règle à 60 pixels pose la tête
/// de lecture, puis COMMAND+B.
fn cut_plan1_at_60(shown: &mut Shown) -> TestResult {
    let plan1 = on(shown, "V1", 30.0)?;
    press(shown, plan1, &[]);
    release(shown, plan1);
    let ruler = rect(shown, "00:00:00.000")?.center().y;
    let tick = pos2(on(shown, "V1", 60.0)?.x, ruler);
    press(shown, tick, &[]);
    release(shown, tick);
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::B);
    shown.harness.step();
    Ok(())
}

/// Un clic choisit plan1, un clic dans la règle à 60 pixels pose la tête
/// de lecture en 3/2 s, et COMMAND+B y coupe plan1 ; puis, Alt tenu, un
/// appui sur le bord d'entrée de la seconde moitié, tiré de 12 pixels,
/// pose sur cette coupe neuve un fondu de deux fois 7/24 s. Une seconde
/// session relit les deux moitiés et les trois fondus ; après chaque
/// geste, la vue est ce qu'elle relit.
///
/// Les mutations qu'elle tue : dans `window/grip.rs`, sous Alt, le bord
/// d'entrée pris pour la coupe de sortie, et le fondu demandé en 3 s, où
/// il y en a déjà un ; dans `domain/desk.rs`, la scène relue jamais mise
/// à la place de l'ancienne, plan1 montré entier après la coupe.
#[test]
fn a_cut_at_the_playhead_then_a_fade_on_it_are_read_back() -> TestResult {
    let site = Site::new("coupe")?;
    if !montage::write(&site, "a_cut_at_the_playhead_then_a_fade_on_it")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    cut_plan1_at_60(&mut shown)?;
    answered(&mut shown)?;
    shown_as_read(&shown, &site)?;
    let cut = on(&shown, "V1", 61.0)?;
    shown.harness.event(Event::ModifiersChanged(Modifiers::ALT));
    press(&mut shown, cut, &[6.0, 12.0]);
    release(&mut shown, cut + vec2(12.0, 0.0));
    shown
        .harness
        .event(Event::ModifiersChanged(Modifiers::NONE));
    answered(&mut shown)?;
    shown_as_read(&shown, &site)?;
    let written = written::read(&site)?;
    let halves = rows(&[
        ["V1", "plan1.mp4", "0/1", "3/2"],
        ["V1", "plan1.mp4", "3/2", "3/1"],
        ["V1", "plan2.mp4", "3/1", "6/1"],
        ["V1", "plan3.mp4", "6/1", "9/1"],
        ["Voix", "voix.wav", "1/1", "11/1"],
    ]);
    assert_eq!(written.clips, halves);
    let fades = rows(&[
        ["V1", "3/2", "7/12"],
        ["V1", "3/1", "1/2"],
        ["V1", "6/1", "1/2"],
    ]);
    assert_eq!(written.fades, fades);
    Ok(())
}

/// Un clic droit en `at`, puis un clic sur l'entrée `entry` du menu ouvert.
fn from_menu(shown: &mut Shown, at: Pos2, entry: &str) {
    shown.harness.hover_at(at);
    for pressed in [true, false] {
        shown.harness.event(Event::PointerButton {
            pos: at,
            button: PointerButton::Secondary,
            pressed,
            modifiers: Modifiers::NONE,
        });
    }
    shown.harness.step();
    shown.harness.step();
    shown.harness.get_by_label(entry).click();
    shown.harness.step();
}

/// Un clic droit sur plan2, « Retirer le fondu avec le précédent » : le
/// fondu de la coupe de 3 s part. Puis, la tête de lecture posée sur cette
/// coupe d'un clic dans la règle à 120 pixels et plan2 resté choisi,
/// Ctrl+T y repose le fondu par défaut, une demi-seconde. Une seconde
/// session relit chaque fois les fondus.
///
/// Les mutations qu'elle tue : dans `client/write/request/setting.rs`,
/// `remove_transition` mal nommé sur le fil, que le serveur refuse ; dans
/// `domain/edit/fades.rs`, une durée par défaut hors de la grille des
/// trames.
#[test]
fn the_menu_takes_a_fade_off_and_command_t_lays_it_back() -> TestResult {
    let site = Site::new("fondu-menu")?;
    if !montage::write(&site, "the_menu_takes_a_fade_off")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let mut shown = Shown::open(&site, &runtime)?;
    shown.until_shown("Voix")?;
    let plan2 = on(&shown, "V1", 180.0)?;
    from_menu(&mut shown, plan2, "Retirer le fondu avec le précédent");
    answered(&mut shown)?;
    shown_as_read(&shown, &site)?;
    assert_eq!(written::read(&site)?.fades, rows(&[["V1", "6/1", "1/2"]]));
    let ruler = rect(&shown, "00:00:00.000")?.center().y;
    let tick = pos2(on(&shown, "V1", 120.0)?.x, ruler);
    press(&mut shown, tick, &[]);
    release(&mut shown, tick);
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::T);
    shown.harness.step();
    answered(&mut shown)?;
    shown_as_read(&shown, &site)?;
    let fades = rows(&[["V1", "3/1", "1/2"], ["V1", "6/1", "1/2"]]);
    assert_eq!(written::read(&site)?.fades, fades);
    Ok(())
}
