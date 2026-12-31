//! L'en-tête de Diffusion dans le harnais (SV-409) : chaque vue s'ouvre
//! depuis son sélecteur et montre ce qu'elle porte, et elle seule.

use std::thread;
use std::time::Duration;

use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;

use super::{TestResult, harness, runtime, tabs};
use crate::buffer::BufferKeys;
use crate::buffer::tests::Fake;
use crate::publish::tests::{Noted, buffer};
use crate::tabs::{Tab, Tabs, TabsConfig};

/// Ce que chaque vue porte, et qu'aucune autre ne montre.
const MARKS: [(&str, &str); 4] = [
    ("Vue d'ensemble", "Par compte"),
    ("Publier", "Nouvelle publication"),
    ("File d'attente", "À venir · 1"),
    ("Connexions", "Enregistrer le site"),
];

/// Dessine jusqu'à ce que rien ne soit plus en route, une seconde au plus.
fn settle(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..100 {
        harness.run();
        let running = ["Relève en cours…", "Lecture en cours…"];
        if running
            .iter()
            .all(|label| harness.query_by_label(label).is_none())
        {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

#[test]
fn each_view_of_broadcast_opens_from_its_header_and_shows_only_its_own() -> TestResult {
    let runtime = runtime()?;
    let mut keys = BufferKeys::default();
    keys.add("k1")?;
    let fake = Fake::new(buffer(&[("ig", "instagram")], &Noted::default()));
    let mut harness = harness(tabs(TabsConfig::default(), &runtime, keys, fake));
    harness.get_by_label("Diffusion").click();
    settle(&mut harness);
    assert_eq!(harness.state().current(), Tab::Broadcast);
    for (view, mark) in MARKS {
        harness.get_by_label(view).click();
        settle(&mut harness);
        assert!(
            harness.query_by_label(mark).is_some(),
            "{view} montre {mark}"
        );
        for (other, theirs) in MARKS {
            if other != view {
                assert!(
                    harness.query_by_label(theirs).is_none(),
                    "{view} sans {theirs}"
                );
            }
        }
    }
    Ok(())
}
