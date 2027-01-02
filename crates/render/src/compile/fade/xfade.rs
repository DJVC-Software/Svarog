//! Le nom que `xfade` donne à chaque forme de transition (SV-444).
//!
//! **Les sens se croisent, et c'est voulu.** Le domaine dit d'où le plan
//! entrant arrive ; `xfade` nomme le sens où sa frontière court. Mesuré
//! sur ffmpeg 9.0.3, à mi-durée d'un rouge vers un bleu : `wipeleft`
//! montre le bleu à **droite** — sa frontière file vers la gauche, l'entrant
//! vient donc de la droite. Il en va de même de `slide*` (les deux plans
//! bougent : la poussée) et de `cover*` (l'entrant seul bouge : le
//! glissement). `up` est la frontière qui monte, l'entrant venant du bas.
//! `render/tests/transitions/library.rs` le garde sur l'image.
//!
//! **Une transition d'extension prend la forme que son manifeste nomme**
//! (SV-552), lue dans le livre des extensions actives ; un paquet absent
//! la rend en fondu enchaîné : la durée, l'emprise et le mélange du son
//! restent ceux que le montage a posés, seule la forme de l'image change
//! (`docs/extensions/transitions.md`).

use svarog_timeline::TransitionKind;

use crate::effect_book::EffectBook;

/// Le nom de `kind` dans l'option `transition` de `xfade`, une
/// transition d'extension lue dans `book`.
pub(in crate::compile) fn named(kind: &TransitionKind, book: &EffectBook) -> &'static str {
    match kind {
        TransitionKind::Extension(placed) => {
            book.transition(placed).map_or("fade", |def| def.xfade)
        }
        TransitionKind::CrossFade => "fade",
        TransitionKind::DipToBlack => "fadeblack",
        TransitionKind::DipToWhite => "fadewhite",
        TransitionKind::WipeFromLeft => "wiperight",
        TransitionKind::WipeFromRight => "wipeleft",
        TransitionKind::WipeFromTop => "wipedown",
        TransitionKind::WipeFromBottom => "wipeup",
        TransitionKind::SlideFromLeft => "coverright",
        TransitionKind::SlideFromRight => "coverleft",
        TransitionKind::SlideFromTop => "coverdown",
        TransitionKind::SlideFromBottom => "coverup",
        TransitionKind::PushFromLeft => "slideright",
        TransitionKind::PushFromRight => "slideleft",
        TransitionKind::PushFromTop => "slidedown",
        TransitionKind::PushFromBottom => "slideup",
        TransitionKind::ZoomIn => "zoomin",
        TransitionKind::CircleOpen => "circleopen",
        TransitionKind::CircleClose => "circleclose",
        TransitionKind::Dissolve => "dissolve",
        TransitionKind::Blur => "hblur",
        TransitionKind::Pixelize => "pixelize",
        TransitionKind::CurtainHorizontal => "horzopen",
        TransitionKind::CurtainVertical => "vertopen",
    }
}

#[cfg(test)]
mod tests {
    use std::collections::HashSet;

    use svarog_timeline::{EffectToken, ExtensionTransition};

    use super::*;

    type TestResult = Result<(), Box<dyn std::error::Error>>;

    #[test]
    fn each_kind_names_its_own_xfade_transition() {
        let named = |kind: TransitionKind| named(&kind, EffectBook::none());
        assert_eq!(named(TransitionKind::CrossFade), "fade");
        assert_eq!(named(TransitionKind::DipToBlack), "fadeblack");
        assert_eq!(named(TransitionKind::DipToWhite), "fadewhite");
        assert_eq!(named(TransitionKind::WipeFromLeft), "wiperight");
        let listed: HashSet<_> = TransitionKind::ALL.into_iter().map(named).collect();
        assert_eq!(
            listed.len(),
            TransitionKind::ALL.len(),
            "deux formes, un nom"
        );
    }

    #[test]
    fn an_extension_transition_without_its_package_is_a_cross_fade() -> TestResult {
        let placed = TransitionKind::Extension(ExtensionTransition {
            extension: EffectToken::new("transitions-plus")?,
            transition: EffectToken::new("vent-droite")?,
        });
        assert_eq!(named(&placed, EffectBook::none()), "fade");
        Ok(())
    }
}
