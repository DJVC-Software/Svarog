//! Une seconde de molette sur `fixtures::large(1_000)`, servi par le vrai
//! `svarog-mcp`, puis une seconde de molette sous Ctrl : la vue défile, puis
//! zoome, et le serveur ne reçoit aucun `timeline_inspect`.
//!
//! Le compte se lit dans le journal du serveur de la fenêtre, sous
//! `RUST_LOG=debug` : rmcp y écrit une ligne `received request` par
//! requête reçue, appel d'outil et nom de l'outil compris
//! (`service.rs:1540` de rmcp 3.3.0). Les dix pages de la lecture y sont
//! comptées d'abord : un journal où le compte ne verrait rien les
//! manquerait, et l'épreuve tomberait au lieu de passer à vide.

#![expect(clippy::float_cmp, reason = "l'abscisse attendue est exacte")]

use std::error::Error as StdError;
use std::fs;
use std::path::Path;
use std::time::Duration;

use egui::accesskit::Role;
use egui::{Event, Modifiers, MouseWheelUnit, Pos2, TouchPhase, pos2, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use svarog_project::{Project, ProjectMeta, save};
use svarog_timeline::fixtures;

use super::shown::Shown;
use super::{Bounded, Site, TestResult};

/// Les requêtes de l'outil `tool` que le serveur qui journalise dans
/// `journal` a reçues.
pub fn received(journal: &Path, tool: &str) -> Result<usize, Box<dyn StdError>> {
    let written = fs::read_to_string(journal)?;
    let request = |line: &&str| line.contains("received request");
    let named = |line: &&str| line.contains(tool);
    Ok(written.lines().filter(request).filter(named).count())
}

/// Les `timeline_inspect` que le serveur de la fenêtre a reçus.
fn inspections(journal: &Path) -> Result<usize, Box<dyn StdError>> {
    received(journal, "timeline_inspect")
}

/// Les clips de V1 que la vue montre, de gauche à droite.
fn clips(shown: &Shown) -> Result<Vec<String>, String> {
    let name = shown.harness.query_by_label("V1").ok_or("V1 absent")?;
    let lane = name.parent().ok_or("V1 sans piste")?;
    let labels = lane.query_all_by_role(Role::Label);
    Ok(labels
        .filter_map(|clip| clip.value())
        .filter(|label| label != "V1")
        .collect())
}

/// Le projet de `fixtures::large(1_000)` écrit en [`Site::project`] :
/// mille clips d'une seconde bout à bout sur V1, sans catalogue ; chaque
/// clip se nomme donc de l'identifiant de son média. La fixture tire ses
/// identifiants d'un seul compteur, la piste d'abord, puis chaque clip et
/// son média : le clip posé à n s est fait du média 2n + 2.
pub fn write_large(site: &Site) -> Result<(), Box<dyn StdError>> {
    let metadata = ProjectMeta {
        name: "Mille clips".to_owned(),
        created_at: 1_700_000_000,
        modified_at: 1_700_000_000,
        app_version: "0.0.0".to_owned(),
    };
    save(
        &Project::new(metadata, fixtures::large(1_000)?),
        &site.project(),
    )?;
    Ok(())
}

/// Une seconde de molette vers la fin de la timeline, le pointeur en
/// `at` : soixante-quatre images de 6,25 points chacune.
fn wheel_for_a_second(shown: &mut Shown, at: Pos2) {
    shown.harness.hover_at(at);
    shown.harness.step();
    for _ in 0..64 {
        shown.harness.event(Event::MouseWheel {
            unit: MouseWheelUnit::Point,
            delta: vec2(0.0, -6.25),
            phase: TouchPhase::Move,
            modifiers: Modifiers::NONE,
        });
        shown.harness.step();
    }
}

/// La borne, en littéral : zéro `timeline_inspect` pendant la seconde. La
/// scène est lue entière à l'attache, en dix pages de cent ; défiler n'en
/// relit aucune.
///
/// Soixante-quatre images de 1/64 s, 6,25 points de molette chacune : la
/// vue avance de 400 pixels, dix secondes à 40 pixels par seconde, et son
/// bord gauche passe du clip posé à 0 s, du média 2, à celui posé à 10 s,
/// du média 22.
///
/// Les mutations qu'elle tue, jouées sur `crates/review` : une lecture
/// relancée à chaque image où la molette tourne (`window.rs`), qui
/// réveille la fenêtre d'une réponse ; chaque clip décalé d'une seconde
/// (`domain/scene/page.rs`), qui met au bord le clip du média 20.
#[test]
fn a_second_of_wheel_over_fixtures_large_sends_no_timeline_inspect() -> TestResult {
    let site = Site::new("molette")?;
    write_large(&site)?;
    let mut command = site.server();
    command.env("RUST_LOG", "debug");
    let runtime = Bounded::new()?;
    let mut shown = Shown::attach(&site, command, &runtime)?;
    shown.until_shown("V1")?;
    let journal = site.dir.join(Shown::JOURNAL);
    assert_eq!(inspections(&journal)?, 10);
    assert_eq!(clips(&shown)?.first().map(String::as_str), Some("2"));
    let zero = shown.harness.query_by_label("00:00:00.000");
    let origin = zero.ok_or("repère 0 absent")?.rect().left();
    let row = shown
        .harness
        .query_by_label("V1")
        .ok_or("V1 absent")?
        .rect();
    while shown.rings.try_recv().is_ok() {}
    wheel_for_a_second(&mut shown, pos2(origin + 200.0, row.center().y));
    // Un appel parti pendant la seconde réveillerait la fenêtre à sa
    // réponse ; le journal, relu ensuite, dit de quel outil.
    let answered = shown.rings.recv_timeout(Duration::from_millis(500));
    assert!(answered.is_err(), "une réponse sans appel de la fenêtre");
    assert_eq!(inspections(&journal)?, 10);
    assert_eq!(clips(&shown)?.first().map(String::as_str), Some("22"));
    let edge = shown
        .harness
        .query_by_label("22")
        .ok_or("clip du média 22 absent")?;
    assert_eq!(edge.rect().left(), origin);
    Ok(())
}

/// Une seconde de molette sous Ctrl, le pointeur en `at` : quatre crans
/// de zoom, chacun laissé s'étaler sur quatre images, puis les images qui
/// restent de la seconde.
fn zoom_for_a_second(shown: &mut Shown, at: Pos2) {
    shown.harness.hover_at(at);
    shown.harness.step();
    for _ in 0..4 {
        shown.harness.event(Event::MouseWheel {
            unit: MouseWheelUnit::Line,
            delta: vec2(0.0, 1.0),
            phase: TouchPhase::Move,
            modifiers: Modifiers::CTRL,
        });
        shown.harness.run_steps(4);
    }
    shown.harness.run_steps(48);
}

/// La borne, en littéral : zéro `timeline_inspect` pendant une seconde de
/// zoom. Le pointeur sur l'instant 5 s, à 200 pixels du repère de l'instant
/// zéro : quatre crans mènent la vue de 40 à 640 pixels par seconde, et le
/// clip posé à 5 s, du média 12, commence toujours sous le pointeur.
///
/// La mutation qu'elle tue, jouée sur `crates/review` : une lecture
/// relancée quand le cran change (`window.rs`), que l'épreuve d'avant ne
/// voit pas, son cran ne bougeant jamais.
#[test]
fn a_second_of_zoom_over_fixtures_large_sends_no_timeline_inspect() -> TestResult {
    let site = Site::new("zoom")?;
    write_large(&site)?;
    let mut command = site.server();
    command.env("RUST_LOG", "debug");
    let runtime = Bounded::new()?;
    let mut shown = Shown::attach(&site, command, &runtime)?;
    shown.until_shown("V1")?;
    let journal = site.dir.join(Shown::JOURNAL);
    assert_eq!(inspections(&journal)?, 10);
    let zero = shown.harness.query_by_label("00:00:00.000");
    let origin = zero.ok_or("repère 0 absent")?.rect().left();
    let row = shown
        .harness
        .query_by_label("V1")
        .ok_or("V1 absent")?
        .rect();
    while shown.rings.try_recv().is_ok() {}
    zoom_for_a_second(&mut shown, pos2(origin + 200.0, row.center().y));
    let answered = shown.rings.recv_timeout(Duration::from_millis(500));
    assert!(answered.is_err(), "une réponse sans appel de la fenêtre");
    assert_eq!(inspections(&journal)?, 10);
    let clip = shown
        .harness
        .query_by_label("12")
        .ok_or("clip du média 12 absent")?
        .rect();
    assert_eq!(
        (clip.left() - origin, clip.right() - origin),
        (200.0, 840.0)
    );
    Ok(())
}
