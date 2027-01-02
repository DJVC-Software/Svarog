//! La forme d'une transition telle que `timeline_inspect` l'écrit : un
//! nom en `snake_case` pour une forme du cœur, la référence
//! `{"extension", "transition"}` pour celle d'une extension (SV-552),
//! celle-là même que `set_transition` reçoit.

use serde_json::{Value, json};
use svarog_timeline::TransitionKind;

/// La forme `kind`, telle que la réponse l'écrit.
pub(super) fn written(kind: &TransitionKind) -> Value {
    match kind {
        TransitionKind::Extension(placed) => json!({
            "extension": placed.extension.as_str(),
            "transition": placed.transition.as_str(),
        }),
        core_kind => json!(core(core_kind)),
    }
}

/// La forme d'une forme du cœur, en `snake_case`.
const fn core(kind: &TransitionKind) -> &'static str {
    match kind {
        // Écrite par `written`, jamais par cette table.
        TransitionKind::Extension(_) => "extension",
        TransitionKind::CrossFade => "cross_fade",
        TransitionKind::DipToBlack => "dip_to_black",
        TransitionKind::DipToWhite => "dip_to_white",
        TransitionKind::WipeFromLeft => "wipe_from_left",
        TransitionKind::WipeFromRight => "wipe_from_right",
        TransitionKind::WipeFromTop => "wipe_from_top",
        TransitionKind::WipeFromBottom => "wipe_from_bottom",
        TransitionKind::SlideFromLeft => "slide_from_left",
        TransitionKind::SlideFromRight => "slide_from_right",
        TransitionKind::SlideFromTop => "slide_from_top",
        TransitionKind::SlideFromBottom => "slide_from_bottom",
        TransitionKind::PushFromLeft => "push_from_left",
        TransitionKind::PushFromRight => "push_from_right",
        TransitionKind::PushFromTop => "push_from_top",
        TransitionKind::PushFromBottom => "push_from_bottom",
        TransitionKind::ZoomIn => "zoom_in",
        TransitionKind::CircleOpen => "circle_open",
        TransitionKind::CircleClose => "circle_close",
        TransitionKind::Dissolve => "dissolve",
        TransitionKind::Blur => "blur",
        TransitionKind::Pixelize => "pixelize",
        TransitionKind::CurtainHorizontal => "curtain_horizontal",
        TransitionKind::CurtainVertical => "curtain_vertical",
    }
}
