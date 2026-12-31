use svarog_timeline::FrameRate;

use super::*;

#[test]
fn the_windows_of_neighbouring_frames_touch_without_overlapping() {
    for rate in [FrameRate::FPS_24, FrameRate::FPS_25, FrameRate::FPS_29_97] {
        for rank in -2..50 {
            assert_eq!(tile(rank, 1, rate).1, tile(rank + 1, 1, rate).0, "{rate:?}");
        }
    }
}

#[test]
fn a_frame_window_is_centred_on_its_instant() {
    // 25 i/s : l'image 2 est à 80 ms, sa fenêtre va de 60 à 100 ms.
    assert_eq!(tile(2, 1, FrameRate::FPS_25), (60_000, 100_000));
    // Une image qui en représente trois s'étend d'une image et demie.
    assert_eq!(tile(3, 3, FrameRate::FPS_25), (60_000, 180_000));
}

#[test]
fn the_frames_of_a_span_are_those_whose_instant_falls_in_it() {
    // 0,12 s à 25 i/s depuis zéro : 0, 40 et 80 ms, pas 120.
    assert_eq!(between((0, 120_000), FrameRate::FPS_25), 0..3);
    // Une borne entre deux images prend la suivante.
    assert_eq!(between((10_000, 130_000), FrameRate::FPS_25), 1..4);
    // 29,97 i/s : l'image 30 tombe à 1,001 s.
    assert_eq!(
        between((1_000_000, 1_001_001), FrameRate::FPS_29_97),
        30..31
    );
}

#[test]
fn neighbouring_frames_leave_one_complement_and_a_gap_two() -> Result<(), Error> {
    let tiles = [
        (0, (-20_000, 20_000)),
        (1, (20_000, 60_000)),
        (9, (340_000, 380_000)),
    ];
    assert_eq!(
        outside(&tiles)?,
        "*(lt(t,-0.02)+gte(t,0.06))*(lt(t,0.34)+gte(t,0.38))"
    );
    Ok(())
}
