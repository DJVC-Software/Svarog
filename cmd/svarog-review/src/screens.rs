//! Les écrans branchés, pour rouvrir les fenêtres détachées là où elles
//! peuvent l'être (SV-456).

use svarog_review::{Screens, screen};

/// Les écrans branchés, que winit lit du système, en points d'egui : une
/// fenêtre détachée gardée sur un écran débranché depuis se rouvre sur le
/// principal (SV-456). Aucun sans fenêtre native.
pub fn read(frame: &eframe::Frame) -> Screens {
    let Some(window) = frame.winit_window() else {
        return Screens::default();
    };
    // Les poignées d'écran sont de winit, qu'eframe ne réexporte pas : leur
    // type ne se nomme pas, ni ne se déduit pour une fermeture partagée.
    macro_rules! rect {
        ($monitor:expr) => {{
            let monitor = $monitor;
            let (origin, size) = (monitor.position(), monitor.size());
            #[expect(
                clippy::cast_possible_truncation,
                reason = "une échelle d'écran tient en f32"
            )]
            let scale = monitor.scale_factor() as f32;
            screen([origin.x, origin.y], [size.width, size.height], scale)
        }};
    }
    let all = window.available_monitors().map(|monitor| rect!(monitor));
    let primary = window.primary_monitor().map(|monitor| rect!(monitor));
    Screens::new(all.collect(), primary)
}
