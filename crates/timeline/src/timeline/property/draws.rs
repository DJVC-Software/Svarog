//! Ce que la propriété globale tire au sort : un catalogue d'un à trois
//! médias de cinq à dix secondes ; une timeline de départ — deux à quatre
//! pistes, la première vidéo, les autres vidéo, audio ou texte ; sur une
//! piste vidéo ou audio, zéro à cinq clips de ces médias bout à bout,
//! espacés de 0 à 2 s, avec ou sans fondu sur chaque coupe ; sur une
//! piste texte, zéro à trois calques — ; et une à huit opérations à y
//! jouer, par rang de piste, rang de clip et trame. Tout tient
//! dans une base sous `u32` : aucun débordement possible, donc chaque
//! échec est une faute de logique. `build` bâtit ce qui est tiré.
//!
//! Les opérations sont par famille, un enum chacune sous [`Draw`] : c'est
//! ce que `play` route, une fonction par famille et sans joker — une
//! variante oubliée ne compile pas.
//!
//! `speed` est le tirage de vitesse que les propriétés par opération
//! partagent : les mêmes cinq vitesses, dont une fractionnaire.

use proptest::prelude::*;

use crate::timeline::tests::frame_ticks;
use crate::track::TrackKind;
use crate::trim::Edge;

/// Un clip tiré au sort : par rang de piste et rang sur la piste.
pub(super) type Pick = (usize, usize);

/// Un clip neuf : le média par rang au catalogue, le début de sa source,
/// ses secondes de source, sa vitesse.
#[derive(Debug, Clone, Copy)]
pub(super) struct NewClip {
    pub(super) media: usize,
    pub(super) start: i64,
    pub(super) seconds: i64,
    pub(super) speed: (i64, u32),
}

/// Une opération tirée au sort, par famille.
#[derive(Debug, Clone, Copy)]
pub(super) enum Draw {
    Place(Place),
    Cut(Cut),
    Reposition(Reposition),
    Removal(Removal),
    Dress(Dress),
    Undo,
    Redo,
}

/// Poser un clip neuf, à un instant sur la trame.
#[derive(Debug, Clone, Copy)]
pub(super) enum Place {
    Insert {
        track: usize,
        at: i64,
        clip: NewClip,
        ripple: bool,
    },
    Overwrite {
        track: usize,
        at: i64,
        clip: NewClip,
    },
}

/// Couper dans un clip désigné par rang : scinder, rogner.
#[derive(Debug, Clone, Copy)]
pub(super) enum Cut {
    Split {
        pick: Pick,
        eighths: i64,
    },
    Trim {
        pick: Pick,
        edge: Edge,
        ticks: i64,
        ripple: bool,
    },
}

/// Replacer un clip désigné par rang : sa place, sa source, sa place
/// entre ses voisins.
#[derive(Debug, Clone, Copy)]
pub(super) enum Reposition {
    Move { pick: Pick, to: usize, at: i64 },
    Slip { pick: Pick, ticks: i64 },
    Slide { pick: Pick, ticks: i64 },
}

/// Retirer un clip, un intervalle d'une piste, un intervalle de toutes.
#[derive(Debug, Clone, Copy)]
pub(super) enum Removal {
    RippleDelete(Pick),
    Lift { track: usize, at: i64, seconds: i64 },
    Extract { at: i64, seconds: i64 },
}

/// Habiller les pistes : liens, calques, fondus. `Link` désigne le second
/// clip par un décalage parmi les autres pistes que celle du premier ;
/// `Unlink` un clip lié par rang ; `SetTransition` une coupe de la piste
/// par rang.
#[derive(Debug, Clone, Copy)]
pub(super) enum Dress {
    Link(Pick, Pick),
    Unlink(usize),
    AddLayer { text: usize, at: i64, seconds: i64 },
    SetTransition { track: usize, cut: usize },
}

/// Une piste de départ : sa nature, ses clips par `(écart avant lui, clip
/// neuf)` — aucun sur une piste texte —, avec ou sans fondu, et ses
/// calques par `(écart, secondes)` — sur une piste texte seulement.
#[derive(Debug)]
pub(super) struct TrackDraw {
    pub(super) kind: TrackKind,
    pub(super) spans: Vec<(i64, NewClip)>,
    pub(super) fades: bool,
    pub(super) layers: Vec<(i64, i64)>,
}

/// Le catalogue — les secondes de chaque média —, la timeline de départ
/// et les opérations à y jouer.
#[derive(Debug)]
pub(super) struct Setup {
    pub(super) media: Vec<i64>,
    pub(super) tracks: Vec<TrackDraw>,
    pub(super) draws: Vec<Draw>,
}

/// Cinq vitesses, dont trois fractionnaires, toutes dans `[1/4, 4]` — ce
/// que le compilateur sait rendre.
///
/// Elles ne sont pas quelconques : un clip occupe `durée ÷ vitesse` de
/// piste, et cette fin doit tomber sur la trame (SV-266). Pour une source
/// d'un nombre entier de secondes et une cadence de `25` i/s, il faut
/// `num | 25 · den` — ce que `(2, 1)` ne tient pas (une seconde à vitesse
/// double occupe 12,5 trames) et que `(24000, 1001)` ne tient pour aucune
/// source en secondes rondes. Le ticket qui publiera la vitesse héritera
/// de cette contrainte.
pub(in crate::timeline) fn speed() -> impl Strategy<Value = (i64, u32)> {
    prop::sample::select(vec![(1, 1), (1, 2), (1, 4), (5, 2), (5, 4)])
}

/// Source de 1 à 3 s prise de 0 à 2 s dans un média d'au moins 5 s : le
/// clip tient toujours dans son média.
fn new_clip() -> impl Strategy<Value = NewClip> {
    (0..3usize, 0..=2i64, 1..=3i64, speed()).prop_map(|(media, start, seconds, speed)| NewClip {
        media,
        start,
        seconds,
        speed,
    })
}

fn pick() -> impl Strategy<Value = Pick> {
    (0..4usize, 0..6usize)
}

/// Un instant dans les douze premières secondes, sur la trame.
fn at() -> impl Strategy<Value = i64> {
    (0..12 * 25i64).prop_map(frame_ticks)
}

/// Un écart de moins de deux secondes, sur la trame, dans les deux sens.
fn delta() -> impl Strategy<Value = i64> {
    (-2 * 25..=2 * 25i64).prop_map(frame_ticks)
}

fn place() -> impl Strategy<Value = Place> {
    prop_oneof![
        (0..4usize, at(), new_clip(), any::<bool>()).prop_map(|(track, at, clip, ripple)| {
            Place::Insert {
                track,
                at,
                clip,
                ripple,
            }
        }),
        (0..4usize, at(), new_clip()).prop_map(|(track, at, clip)| Place::Overwrite {
            track,
            at,
            clip
        }),
    ]
}

fn cut() -> impl Strategy<Value = Cut> {
    let edge = prop::sample::select(vec![Edge::In, Edge::Out]);
    prop_oneof![
        (pick(), 1..=7i64).prop_map(|(pick, eighths)| Cut::Split { pick, eighths }),
        (pick(), edge, delta(), any::<bool>()).prop_map(|(pick, edge, ticks, ripple)| {
            Cut::Trim {
                pick,
                edge,
                ticks,
                ripple,
            }
        }),
    ]
}

fn reposition() -> impl Strategy<Value = Reposition> {
    prop_oneof![
        (pick(), 0..4usize, at()).prop_map(|(pick, to, at)| Reposition::Move { pick, to, at }),
        (pick(), delta()).prop_map(|(pick, ticks)| Reposition::Slip { pick, ticks }),
        (pick(), delta()).prop_map(|(pick, ticks)| Reposition::Slide { pick, ticks }),
    ]
}

fn removal() -> impl Strategy<Value = Removal> {
    prop_oneof![
        pick().prop_map(Removal::RippleDelete),
        (0..4usize, at(), 1..=3i64).prop_map(|(track, at, seconds)| Removal::Lift {
            track,
            at,
            seconds
        }),
        (at(), 1..=3i64).prop_map(|(at, seconds)| Removal::Extract { at, seconds }),
    ]
}

fn dress() -> impl Strategy<Value = Dress> {
    prop_oneof![
        2 => (pick(), pick()).prop_map(|(pick, other)| Dress::Link(pick, other)),
        1 => (0..6usize).prop_map(Dress::Unlink),
        2 => (0..4usize, at(), 1..=3i64)
            .prop_map(|(text, at, seconds)| Dress::AddLayer { text, at, seconds }),
        2 => (0..4usize, 0..6usize).prop_map(|(track, cut)| Dress::SetTransition { track, cut }),
    ]
}

fn draw() -> impl Strategy<Value = Draw> {
    prop_oneof![
        2 => place().prop_map(Draw::Place),
        2 => cut().prop_map(Draw::Cut),
        3 => reposition().prop_map(Draw::Reposition),
        3 => removal().prop_map(Draw::Removal),
        3 => dress().prop_map(Draw::Dress),
        1 => Just(Draw::Undo),
        1 => Just(Draw::Redo),
    ]
}

fn track_draw(kind: impl Strategy<Value = TrackKind>) -> impl Strategy<Value = TrackDraw> {
    (
        kind,
        prop::collection::vec((0..=2i64, new_clip()), 0..6),
        any::<bool>(),
        prop::collection::vec((0..=2i64, 1..=2i64), 0..4),
    )
        .prop_map(|(kind, spans, fades, layers)| TrackDraw {
            kind,
            spans,
            fades,
            layers,
        })
}

pub(super) fn setup() -> impl Strategy<Value = Setup> {
    let kind = prop::sample::select(vec![TrackKind::Video, TrackKind::Audio, TrackKind::Text]);
    (
        prop::collection::vec(5..=10i64, 1..=3),
        track_draw(Just(TrackKind::Video)),
        prop::collection::vec(track_draw(kind), 1..=3),
        prop::collection::vec(draw(), 1..=8),
    )
        .prop_map(|(media, first, rest, draws)| {
            let mut tracks = vec![first];
            tracks.extend(rest);
            Setup {
                media,
                tracks,
                draws,
            }
        })
}
