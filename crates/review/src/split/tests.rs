//! La disposition et les écrans, sans fenêtre : ce qui se garde, ce qui
//! se relit, et où une fenêtre se rouvre.

use egui::{Rect, pos2, vec2};
use serde_json::json;

use super::{Layout, Pane, Placement, Screens, screen};

/// Deux écrans côte à côte, le principal à gauche.
fn two_screens() -> Screens {
    let left = Rect::from_min_size(pos2(0.0, 0.0), vec2(1_920.0, 1_080.0));
    let right = Rect::from_min_size(pos2(1_920.0, 0.0), vec2(2_560.0, 1_440.0));
    Screens::new(vec![left, right], Some(left))
}

#[test]
fn a_file_without_windows_opens_everything_attached() {
    assert!(Layout::read(serde_json::Value::Null).windows().is_empty());
    assert!(Layout::read(json!("n'importe quoi")).windows().is_empty());
}

#[test]
fn an_unknown_pane_or_a_duplicate_is_forgotten_and_the_rest_kept() {
    let layout = Layout::read(json!([
        { "pane": "monitor", "at": [2000, 40], "size": [1280, 720] },
        { "pane": "fenetre-du-futur" },
        { "pane": "monitor", "at": [0, 0] },
        { "pane": "broadcast" },
    ]));
    let panes: Vec<Pane> = layout
        .windows()
        .iter()
        .map(|placement| placement.pane)
        .collect();
    assert_eq!(panes, vec![Pane::Monitor, Pane::Broadcast]);
    assert_eq!(layout.windows()[0].at, Some([2000, 40]));
}

#[test]
fn an_absurd_size_or_position_is_forgotten_but_the_window_stays_detached() {
    let layout = Layout::read(json!([
        { "pane": "timeline", "at": [99_999_999, 0], "size": [0, -4] },
    ]));
    assert_eq!(layout.windows(), &[Placement::new(Pane::Timeline)]);
}

#[test]
fn detaching_then_attaching_gives_back_the_layout_of_before() {
    let mut layout = Layout::default();
    layout.detach(Pane::Inspector, Some(pos2(2_100.4, 80.6)));
    layout.detach(Pane::Inspector, None);
    assert_eq!(layout.windows().len(), 1);
    assert_eq!(layout.windows()[0].at, Some([2_100, 81]));
    assert!(layout.attach(Pane::Inspector));
    assert!(!layout.attach(Pane::Inspector));
    assert_eq!(layout, Layout::default());
}

#[test]
fn attaching_everything_says_whether_anything_was_detached() {
    let mut layout = Layout::default();
    assert!(!layout.attach_all());
    layout.detach(Pane::Broadcast, None);
    layout.detach(Pane::Sources, None);
    assert!(layout.attach_all());
    assert!(layout.windows().is_empty());
}

#[test]
fn a_moved_window_is_kept_and_an_unknown_value_keeps_the_one_before() {
    let mut layout = Layout::default();
    layout.detach(Pane::Monitor, None);
    let moved = Placement {
        pane: Pane::Monitor,
        at: Some([1_940, 20]),
        size: Some([1_200, 700]),
    };
    assert!(layout.see(moved));
    assert!(!layout.see(moved));
    // Sous Wayland, la position n'est jamais connue : elle reste.
    let resized = Placement {
        at: None,
        size: Some([1_000, 600]),
        ..moved
    };
    assert!(layout.see(resized));
    assert_eq!(layout.windows()[0].at, Some([1_940, 20]));
    assert!(!layout.see(Placement::new(Pane::Timeline)), "pas détachée");
}

#[test]
fn the_layout_written_reads_back_the_same() -> Result<(), serde_json::Error> {
    let mut layout = Layout::default();
    layout.detach(Pane::Editing, Some(pos2(1_930.0, 10.0)));
    layout.detach(Pane::Timeline, None);
    assert!(layout.mask(Pane::Inspector));
    let written = serde_json::to_value(&layout)?;
    let mut read = Layout::read(written["windows"].clone());
    read.read_masked(written["masked"].clone());
    assert_eq!(read, layout);
    Ok(())
}

/// La mutation qu'elle tue, dans `split/layout.rs` : la timeline masquée,
/// un doublon gardé, ou un panneau masqué resté dans sa fenêtre.
#[test]
fn only_the_maskable_panels_are_read_masked_and_they_leave_their_window() {
    let mut layout = Layout::read(json!([{ "pane": "monitor" }]));
    layout.read_masked(json!([
        "timeline",
        "monitor",
        "monitor",
        "inconnu",
        "inspector"
    ]));
    assert!(layout.masks(Pane::Monitor) && layout.masks(Pane::Inspector));
    assert!(!layout.masks(Pane::Timeline));
    assert!(layout.windows().is_empty(), "le moniteur masqué rattaché");
    assert!(!layout.mask(Pane::Timeline));
}

/// La mutation qu'elle tue, dans `split/layout.rs` : un panneau détaché
/// qui resterait masqué, sa fenêtre jamais montrée.
#[test]
fn detaching_a_masked_panel_shows_it_in_its_window() {
    let mut layout = Layout::default();
    assert!(layout.mask(Pane::Sources));
    layout.detach(Pane::Sources, None);
    assert!(!layout.masks(Pane::Sources));
    assert!(layout.holds(Pane::Sources));
}

#[test]
fn a_window_on_a_plugged_screen_opens_where_it_was() {
    let at = pos2(2_400.0, 100.0);
    assert_eq!(
        two_screens().place(Some(at), vec2(1_280.0, 720.0)),
        Some(at)
    );
}

#[test]
fn a_window_of_an_unplugged_screen_opens_centred_on_the_primary() {
    let left = Rect::from_min_size(pos2(0.0, 0.0), vec2(1_920.0, 1_080.0));
    let alone = Screens::new(vec![left], Some(left));
    let placed = alone.place(Some(pos2(2_400.0, 100.0)), vec2(1_280.0, 720.0));
    assert_eq!(placed, Some(pos2(320.0, 180.0)));
}

#[test]
fn a_window_whose_title_bar_hangs_above_every_screen_comes_back() {
    let placed = two_screens().place(Some(pos2(100.0, -400.0)), vec2(800.0, 600.0));
    assert_eq!(placed, Some(pos2(560.0, 240.0)));
}

#[test]
fn without_a_screen_list_the_kept_position_is_trusted() {
    let at = pos2(5_000.0, 5_000.0);
    assert_eq!(
        Screens::default().place(Some(at), vec2(800.0, 600.0)),
        Some(at)
    );
    assert_eq!(two_screens().place(None, vec2(800.0, 600.0)), None);
}

#[test]
fn a_screen_is_read_in_points_at_its_scale() {
    let rect = screen([3_840, 0], [3_840, 2_160], 2.0);
    assert_eq!(
        rect,
        Rect::from_min_size(pos2(1_920.0, 0.0), vec2(1_920.0, 1_080.0))
    );
}

#[test]
fn each_pane_has_its_own_viewport_and_a_titled_window() {
    let panes = [
        Pane::Editing,
        Pane::Broadcast,
        Pane::Converter,
        Pane::Settings,
        Pane::Sources,
        Pane::Monitor,
        Pane::Timeline,
        Pane::Inspector,
    ];
    for (rank, pane) in panes.iter().enumerate() {
        assert!(pane.title().starts_with("Svarog — "), "{pane:?}");
        assert!(
            panes[..rank]
                .iter()
                .all(|other| other.viewport() != pane.viewport())
        );
    }
    assert_eq!(Pane::Broadcast.title(), "Svarog — Diffusion");
}
