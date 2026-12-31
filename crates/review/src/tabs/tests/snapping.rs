//! L'aimant de la musique dans Réglages (SV-452) : le choix se garde avec
//! les onglets, et la timeline le lit dans le contexte.

use egui::Id;
use egui_kittest::kittest::Queryable;

use super::{TabsConfig, TestResult, shown};
use crate::domain::MusicSnap;

/// Ce que la timeline lirait du contexte du harnais.
fn read(harness: &egui_kittest::Harness<'_, super::Tabs>) -> Option<MusicSnap> {
    harness.ctx.data(|data| data.get_temp(Id::NULL))
}

#[test]
fn bars_chosen_in_settings_reach_the_timeline_and_the_change_is_given_once() -> TestResult {
    let (mut harness, _runtime) = shown(TabsConfig::default())?;
    assert_eq!(read(&harness), Some(MusicSnap::Beats));
    harness.get_by_label("Réglages").click();
    harness.run();
    harness.get_by_label("Mesures").click();
    harness.run();
    assert_eq!(read(&harness), Some(MusicSnap::Bars));
    let changed = harness.state_mut().take_changed().map(TabsConfig::snap);
    assert_eq!(changed, Some(MusicSnap::Bars));
    assert!(harness.state_mut().take_changed().is_none());
    Ok(())
}

#[test]
fn the_choice_is_written_and_read_back_and_an_unknown_one_reads_as_beats() -> TestResult {
    let mut config = TabsConfig::default();
    config.set_snap(MusicSnap::Off);
    let read = TabsConfig::read(&config.write()?);
    assert_eq!(read.snap(), MusicSnap::Off);
    let unknown = TabsConfig::read(br#"{"order":["editing"],"snap":"croches"}"#);
    assert_eq!(unknown.snap(), MusicSnap::Beats);
    assert_eq!(unknown.shown().first(), Some(&super::Tab::Editing));
    Ok(())
}
