//! Les gestes de la propriété : un tirage par opération de l'éditeur, les
//! retours en arrière, les refaits et les gestes groupés (SV-274) compris.
//!
//! Les pistes se désignent par rang, les clips et les calques par rang sur
//! leur piste : une séquence en ajoute et en retire, et un rang désigne
//! toujours quelque chose tant qu'il reste une piste. Les instants et les
//! écarts sont sur la trame, dans les douze premières secondes : depuis
//! SV-266, une borne de clip ou de calque hors grille est refusée, et un
//! tirage au tick ne mesurerait plus que ce refus.

use proptest::prelude::*;
use proptest::strategy::ValueTree;
use proptest::test_runner::{Reason, TestRunner};

use crate::timeline::tests::frame_ticks;
use crate::trim::Edge;
use crate::volume::Volume;

/// Un clip ou un calque tiré au sort : par rang de piste et rang sur la
/// piste.
pub(super) type Pick = (usize, usize);

/// Un geste tiré au sort.
#[derive(Debug, Clone, Copy)]
pub(super) enum Draw {
    AddTrack(usize),
    RemoveTrack(usize),
    Lock(usize, bool),
    Mute(usize, bool),
    Volume(usize, Volume),
    Rename(usize),
    AddClip(usize, i64, i64),
    RemoveClip(Pick),
    Insert(usize, i64, bool),
    Overwrite(usize, i64, i64),
    Split(usize, i64),
    Trim(Pick, Edge, i64, bool),
    RippleDelete(Pick),
    Lift(usize, i64, i64),
    Extract(i64, i64),
    Move(Pick, usize, i64),
    Slip(Pick, i64),
    Slide(Pick, i64),
    Link([Pick; 2]),
    Unlink(Pick),
    Enable(Pick, bool),
    Speed(Pick, (i64, u32)),
    SetTransition(Pick),
    RemoveTransition(Pick),
    AddLayer(usize, i64, i64),
    UpdateLayer(Pick, i64, i64),
    RemoveLayer(Pick),
    AddMarker(i64),
    RemoveMarker(usize),
    AddRegion(i64, i64),
    RemoveRegion(usize),
    /// Les pistes par rang, en masque ; toutes s'il est nul.
    SplitAll(u8, i64),
    /// Les `n` premiers clips tirés, deux pouvant être le même.
    RippleDeleteClips([Pick; 3], usize),
    /// De même.
    LiftClips([Pick; 3], usize),
    Undo,
    Redo,
}

fn pick() -> impl Strategy<Value = Pick> {
    (0..4usize, 0..5usize)
}

/// Trois clips tirés pour une sélection.
fn selection() -> impl Strategy<Value = [Pick; 3]> {
    [pick(), pick(), pick()]
}

/// Un instant dans les douze premières secondes, sur la trame.
fn at() -> impl Strategy<Value = i64> {
    (0..12 * 25i64).prop_map(frame_ticks)
}

/// Un écart de moins de deux secondes, sur la trame, dans les deux sens.
fn delta() -> impl Strategy<Value = i64> {
    (-2 * 25..=2 * 25i64).prop_map(frame_ticks)
}

/// Une vitesse : nulle, que l'écriture refuse ; normale ; plus lente, qui
/// allonge jusqu'au voisin ; plus rapide, dont la fin tombe sur la trame
/// ou entre deux selon la durée du clip.
fn speed() -> impl Strategy<Value = (i64, u32)> {
    prop::sample::select(vec![(0, 1), (1, 1), (1, 2), (2, 1), (4, 1), (5, 4)])
}

fn volume() -> impl Strategy<Value = Draw> {
    (0..4usize, 0..=Volume::MAX)
        .prop_map(|(track, percent)| Draw::Volume(track, Volume::new(percent).unwrap_or_default()))
}

pub(super) fn draw() -> impl Strategy<Value = Draw> {
    prop_oneof![
        1 => (0..4usize).prop_map(Draw::AddTrack),
        1 => (0..4usize).prop_map(Draw::RemoveTrack),
        1 => (0..4usize, any::<bool>()).prop_map(|(track, on)| Draw::Lock(track, on)),
        1 => (0..4usize, any::<bool>()).prop_map(|(track, on)| Draw::Mute(track, on)),
        1 => volume(),
        1 => (0..4usize).prop_map(Draw::Rename),
        2 => (0..4usize, at(), 1..=3i64).prop_map(|(track, at, s)| Draw::AddClip(track, at, s)),
        2 => pick().prop_map(Draw::RemoveClip),
        3 => (0..4usize, at(), any::<bool>()).prop_map(|(t, at, all)| Draw::Insert(t, at, all)),
        3 => (0..4usize, at(), 1..=3i64).prop_map(|(t, at, s)| Draw::Overwrite(t, at, s)),
        3 => (0..4usize, at()).prop_map(|(track, at)| Draw::Split(track, at)),
        3 => (pick(), prop::sample::select(vec![Edge::In, Edge::Out]), delta(), any::<bool>())
            .prop_map(|(pick, edge, delta, ripple)| Draw::Trim(pick, edge, delta, ripple)),
        2 => pick().prop_map(Draw::RippleDelete),
        2 => (0..4usize, at(), at()).prop_map(|(track, a, b)| Draw::Lift(track, a, b)),
        2 => (at(), at()).prop_map(|(a, b)| Draw::Extract(a, b)),
        2 => (pick(), 0..4usize, at()).prop_map(|(pick, to, at)| Draw::Move(pick, to, at)),
        2 => (pick(), delta()).prop_map(|(pick, delta)| Draw::Slip(pick, delta)),
        2 => (pick(), delta()).prop_map(|(pick, delta)| Draw::Slide(pick, delta)),
        2 => [pick(), pick()].prop_map(Draw::Link),
        1 => pick().prop_map(Draw::Unlink),
        1 => (pick(), any::<bool>()).prop_map(|(pick, on)| Draw::Enable(pick, on)),
        2 => (pick(), speed()).prop_map(|(pick, speed)| Draw::Speed(pick, speed)),
        2 => pick().prop_map(Draw::SetTransition),
        1 => pick().prop_map(Draw::RemoveTransition),
        2 => (0..4usize, at(), 1..=3i64).prop_map(|(t, at, s)| Draw::AddLayer(t, at, s)),
        2 => (pick(), at(), 1..=3i64).prop_map(|(pick, at, s)| Draw::UpdateLayer(pick, at, s)),
        1 => pick().prop_map(Draw::RemoveLayer),
        1 => at().prop_map(Draw::AddMarker),
        1 => (0..3usize).prop_map(Draw::RemoveMarker),
        1 => (at(), 1..=3i64).prop_map(|(at, s)| Draw::AddRegion(at, s)),
        1 => (0..3usize).prop_map(Draw::RemoveRegion),
        2 => (0..16u8, at()).prop_map(|(mask, at)| Draw::SplitAll(mask, at)),
        2 => (selection(), 1..=3usize).prop_map(|(picks, n)| Draw::RippleDeleteClips(picks, n)),
        2 => (selection(), 1..=3usize).prop_map(|(picks, n)| Draw::LiftClips(picks, n)),
        2 => Just(Draw::Undo),
        2 => Just(Draw::Redo),
    ]
}

/// Les trois gestes de SV-274 sont tirés. La propriété passerait sans
/// eux : elle ne verrait plus un geste défait puis refait en un pas, ni
/// le refus d'un geste dont une commande a déjà écrit. Mille tirages d'un
/// générateur fixe.
#[test]
fn the_three_gestures_are_drawn() -> Result<(), Reason> {
    let mut runner = TestRunner::deterministic();
    let mut drawn = [false; 3];
    for _ in 0..1_000 {
        match draw().new_tree(&mut runner)?.current() {
            Draw::SplitAll(..) => drawn[0] = true,
            Draw::RippleDeleteClips(..) => drawn[1] = true,
            Draw::LiftClips(..) => drawn[2] = true,
            _ => {}
        }
    }
    assert_eq!(
        drawn, [true; 3],
        "split_all, ripple_delete_clips, lift_clips"
    );
    Ok(())
}
