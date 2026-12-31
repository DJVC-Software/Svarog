//! La propriété globale des invariants (SV-047), tenue sous `proptest` :
//! après toute séquence d'opérations tirées au sort — insertion,
//! écrasement, scission, rognage, déplacement, glissement de source ou
//! entre voisins, ripple delete, lift, extract, lien et délien, calque,
//! fondu, retours en arrière et refaits, par l'éditeur — sur une timeline
//! de départ tirée au sort, les invariants passent ; la durée est la fin
//! du dernier clip ou calque, relue par un parcours ; chaque piste porte
//! ses clips et ses calques par instant de début strictement croissant,
//! sans qu'aucune paire ne partage un instant ; et l'index par
//! identifiant est exactement ce que les pistes portent. Un refus est
//! celui qu'une règle prévoit, et n'a rien écrit.
//!
//! Une opération qui ne trouve pas sa cible ne joue pas, et un refus
//! prévu passe : la propriété tiendrait sur du vide. Une séquence connue,
//! une opération par famille, garde contre cela : chacune y passe.
//!
//! Dix mille cas par défaut — ce que `just test` joue, en CI comme sur un
//! poste, en une quinzaine de secondes — ; `PROPTEST_CASES` les remplace,
//! ce que les propriétés par opération, à leur millier de cas fixe,
//! ignorent. La nocturne en joue cent mille par `just properties`, sous
//! le profil nextest par défaut, dont le palier lent n'arrête rien, et non
//! `ci`, qui tue à 120 s. Un cas minimisé devient un test nommé ici ; le
//! fichier de rejeu (`proptest-regressions/`) ne se commite pas.

use std::collections::BTreeMap;

use proptest::prelude::*;
use proptest::test_runner::{TestCaseError, contextualize_config};

use crate::error::Error;
use crate::ids::{ClipId, TrackId};
use crate::range::TimeRange;
use crate::timecode::Timecode;
use crate::timeline::tests::seconds;
use crate::timeline::{LinkGroup, Timeline};
use crate::track::{Track, TrackKind};

use self::build::assemble;
use self::draws::{Cut, Draw, Dress, NewClip, Place, Removal, Reposition, Setup, TrackDraw, setup};
use self::play::{Played, play};
use self::refusal::refusal_fits;

mod build;
pub(in crate::timeline) mod draws;
mod play;
mod refusal;
mod targets;

/// Dix mille cas, sauf si `PROPTEST_CASES` en demande d'autres.
fn config() -> ProptestConfig {
    contextualize_config(ProptestConfig {
        cases: 10_000,
        ..ProptestConfig::default()
    })
}

/// Où chaque clip est posé, relu sur les pistes, jamais dans l'index.
type Placements = BTreeMap<ClipId, (TrackId, Timecode)>;

fn placements(timeline: &Timeline) -> Placements {
    let mut seen = BTreeMap::new();
    for track in timeline.tracks() {
        for (start, clip) in track.clips() {
            seen.insert(clip.id, (track.id(), *start));
        }
    }
    seen
}

/// Ce qu'un refus doit laisser tel quel : les pistes et les groupes de
/// liens.
fn shape(timeline: &Timeline) -> (Vec<Track>, Vec<LinkGroup>) {
    (
        timeline.tracks().to_vec(),
        timeline.link_groups().cloned().collect(),
    )
}

/// La fin du dernier clip ou calque, relue par un parcours de toutes les
/// pistes, jamais sous zéro : ce que `duration` doit rendre.
fn latest_end(timeline: &Timeline) -> Result<Timecode, Error> {
    let mut end = seconds(0)?;
    for track in timeline.tracks() {
        for clip in track.clips().values() {
            end = end.max(clip.timeline_range()?.end());
        }
        for layer in track.layers() {
            end = end.max(layer.range.end());
        }
    }
    Ok(end)
}

/// Chaque intervalle commence strictement après le précédent, et à sa fin
/// au plus tôt : triés, disjoints.
fn sorted_and_disjoint(ranges: &[TimeRange], what: &str) -> Result<(), TestCaseError> {
    for pair in ranges.windows(2) {
        let (a, b) = (pair[0], pair[1]);
        prop_assert!(a.start() < b.start(), "{what} : {a:?} puis {b:?}");
        prop_assert!(
            a.end() <= b.start(),
            "{what} : {a:?} et {b:?} se chevauchent"
        );
    }
    Ok(())
}

/// Sur chaque piste, les clips sont indexés par leur position, triés et
/// disjoints ; les calques aussi.
fn tracks_sorted(timeline: &Timeline) -> Result<(), TestCaseError> {
    for track in timeline.tracks() {
        let mut clips = Vec::with_capacity(track.clips().len());
        for (start, clip) in track.clips() {
            prop_assert_eq!(*start, clip.position, "{:?} indexé ailleurs", clip.id);
            clips.push(clip.timeline_range()?);
        }
        sorted_and_disjoint(&clips, "clips")?;
        let layers: Vec<TimeRange> = track.layers().map(|layer| layer.range).collect();
        sorted_and_disjoint(&layers, "calques")?;
    }
    Ok(())
}

/// Les invariants passent, la durée est la fin relue, les pistes sont
/// triées, et l'index, relu tel quel, est exactement ce que les pistes
/// portent.
fn check(timeline: &Timeline) -> Result<(), TestCaseError> {
    prop_assert_eq!(timeline.check_invariants(), Ok(()));
    prop_assert_eq!(timeline.duration(), latest_end(timeline)?);
    tracks_sorted(timeline)?;
    let mirrored: Placements = timeline
        .index
        .entries()
        .map(|(id, placement)| (id, (placement.track, placement.start)))
        .collect();
    prop_assert_eq!(mirrored, placements(timeline));
    Ok(())
}

proptest! {
    #![proptest_config(config())]

    #[test]
    fn every_sequence_of_operations_keeps_the_invariants(setup in setup()) {
        let (mut editor, library) = assemble(&setup)?;
        check(editor.timeline())?;
        for draw in setup.draws {
            let before = shape(editor.timeline());
            match play(&mut editor, &library, draw)? {
                Played::Accepted | Played::Skipped => {}
                Played::Refused(error) if refusal_fits(draw, &error) => {
                    prop_assert_eq!(shape(editor.timeline()), before, "rien d'écrit sur refus");
                }
                Played::Refused(other) => {
                    return Err(TestCaseError::fail(format!("{draw:?} : {other}")));
                }
            }
            check(editor.timeline())?;
        }
    }
}

/// Une seconde de source prise à 2 s d'un média de 10 s, à vitesse 1 :
/// elle glisse d'une seconde dans les deux sens sans sortir du média.
fn one_second() -> NewClip {
    NewClip {
        media: 0,
        start: 2,
        seconds: 1,
        speed: (1, 1),
    }
}

fn bare(kind: TrackKind, spans: Vec<(i64, NewClip)>) -> TrackDraw {
    TrackDraw {
        kind,
        spans,
        fades: false,
        layers: Vec::new(),
    }
}

/// Un média de 10 s ; deux pistes vidéo de deux clips d'une seconde bout
/// à bout, une piste texte nue ; puis une opération par famille, chacune
/// avec sa cible : poser en tête de la première piste, scinder ce clip
/// en son milieu, glisser la source du premier clip de la deuxième piste,
/// lever sa première seconde, poser un calque sur la piste texte, défaire,
/// refaire.
fn known() -> Setup {
    let clips = vec![(0, one_second()), (0, one_second())];
    Setup {
        media: vec![10],
        tracks: vec![
            bare(TrackKind::Video, clips.clone()),
            bare(TrackKind::Video, clips),
            bare(TrackKind::Text, Vec::new()),
        ],
        draws: vec![
            Draw::Place(Place::Insert {
                track: 0,
                at: 0,
                clip: one_second(),
                ripple: false,
            }),
            Draw::Cut(Cut::Split {
                pick: (0, 0),
                eighths: 4,
            }),
            Draw::Reposition(Reposition::Slip {
                pick: (1, 0),
                ticks: 48_000,
            }),
            Draw::Removal(Removal::Lift {
                track: 1,
                at: 0,
                seconds: 1,
            }),
            Draw::Dress(Dress::AddLayer {
                text: 0,
                at: 0,
                seconds: 1,
            }),
            Draw::Undo,
            Draw::Redo,
        ],
    }
}

/// Chaque famille d'opérations passe au moins une fois sur la séquence
/// connue : ni sans cible, ni refusée.
#[test]
fn every_family_is_accepted_on_the_known_sequence() -> Result<(), Error> {
    let setup = known();
    let (mut editor, library) = assemble(&setup)?;
    for draw in setup.draws {
        let played = play(&mut editor, &library, draw)?;
        assert!(matches!(played, Played::Accepted), "{draw:?} : {played:?}");
    }
    Ok(())
}
