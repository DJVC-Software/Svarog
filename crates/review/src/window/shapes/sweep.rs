//! Les volets, glissements, poussées et rideaux d'une vignette (SV-444) :
//! un plan qui entre par un bord, ou une bande qui s'ouvre au milieu.

use egui::{Painter, Rect, Vec2, vec2};
use svarog_timeline::TransitionKind;

use super::thumb::{Letter, plan};

/// Les plans de `kind` à la progression `p` dans `screen`, et leurs
/// lettres : l'entrant sur ce qu'il couvre, le sortant sur le reste ; la
/// bande d'un rideau ne laisse de place qu'à l'entrant.
pub(super) fn sweep(painter: &Painter, screen: Rect, kind: &TransitionKind, p: f32) -> Vec<Letter> {
    let Some((family, from)) = bearing(kind) else {
        return Vec::new();
    };
    let away = vec2(from.x * screen.width(), from.y * screen.height());
    let entering = screen.translate(away * (1.0 - p));
    match family {
        Family::Wipe => {
            plan(painter, screen, false, 1.0);
            let clip = entering.intersect(screen);
            plan(&painter.with_clip_rect(clip), screen, true, 1.0);
        }
        Family::Slide => {
            plan(painter, screen, false, 1.0);
            plan(painter, entering, true, 1.0);
        }
        Family::Push => {
            plan(painter, screen.translate(-away * p), false, 1.0);
            plan(painter, entering, true, 1.0);
        }
        Family::Curtain => {
            plan(painter, screen, false, 1.0);
            let open = vec2(1.0 - from.x * (1.0 - p), 1.0 - from.y * (1.0 - p));
            let band = Rect::from_center_size(screen.center(), screen.size() * open);
            plan(&painter.with_clip_rect(band), screen, true, 1.0);
            return vec![(band, true)];
        }
    }
    let covered = entering.intersect(screen);
    vec![(covered, true), (rest(screen, covered, from), false)]
}

/// Ce que `covered`, entré par le bord `from`, laisse de `screen`.
fn rest(screen: Rect, covered: Rect, from: Vec2) -> Rect {
    let mut rest = screen;
    if from.x < 0.0 {
        rest.min.x = covered.max.x;
    } else if from.x > 0.0 {
        rest.max.x = covered.min.x;
    } else if from.y < 0.0 {
        rest.min.y = covered.max.y;
    } else {
        rest.max.y = covered.min.y;
    }
    rest
}

/// Comment un plan entre.
enum Family {
    Wipe,
    Slide,
    Push,
    Curtain,
}

/// La famille de `kind`, et le bord d'où l'entrant arrive en unités de
/// l'image ; pour un rideau, l'axe sur lequel la bande s'ouvre ; `None`
/// pour une forme qui n'entre par aucun bord.
fn bearing(kind: &TransitionKind) -> Option<(Family, Vec2)> {
    use TransitionKind as K;
    let (left, right, top, bottom) = (
        vec2(-1.0, 0.0),
        vec2(1.0, 0.0),
        vec2(0.0, -1.0),
        vec2(0.0, 1.0),
    );
    match kind {
        K::WipeFromLeft => Some((Family::Wipe, left)),
        K::WipeFromRight => Some((Family::Wipe, right)),
        K::WipeFromTop => Some((Family::Wipe, top)),
        K::WipeFromBottom => Some((Family::Wipe, bottom)),
        K::SlideFromLeft => Some((Family::Slide, left)),
        K::SlideFromRight => Some((Family::Slide, right)),
        K::SlideFromTop => Some((Family::Slide, top)),
        K::SlideFromBottom => Some((Family::Slide, bottom)),
        K::PushFromLeft => Some((Family::Push, left)),
        K::PushFromRight => Some((Family::Push, right)),
        K::PushFromTop => Some((Family::Push, top)),
        K::PushFromBottom => Some((Family::Push, bottom)),
        K::CurtainHorizontal => Some((Family::Curtain, bottom)),
        K::CurtainVertical => Some((Family::Curtain, right)),
        _ => None,
    }
}
