//! L'inspecteur sans rien de choisi (SV-466) : il dit comment choisir, et
//! se tait dès qu'un clip est choisi.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs`.

use egui_kittest::kittest::Queryable;

use super::keyed::click_at;
use super::mouse::accepts;
use super::{Shown, TestResult};
use crate::window::inspector::IDLE;

/// Vrai si l'inspecteur dit qu'il n'a rien de choisi.
fn said(shown: &Shown) -> bool {
    shown.harness.query_all_by_label(IDLE).next().is_some()
}

/// LE CRITÈRE : rien de choisi, l'inspecteur le dit ; un clic sur un clip
/// remplace ce mot par la carte du clip.
///
/// La mutation qu'elle tue, dans `window/inspector.rs` : l'inspecteur
/// vide qui ne montre que son titre.
#[test]
fn an_empty_inspector_says_how_to_choose() -> TestResult {
    let mut shown = Shown::wide(accepts)?;
    shown.until(|shown| {
        shown
            .harness
            .query_all_by_label("voix.wav")
            .next()
            .is_some()
    })?;
    assert!(said(&shown), "l'inspecteur vide ne dit rien");
    click_at(&mut shown, Some("V1"), 160.0)?;
    assert!(!said(&shown), "le mot reste sur un clip choisi");
    Ok(())
}
