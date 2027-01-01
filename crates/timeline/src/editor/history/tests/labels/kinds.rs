//! La liste des variantes d'[`EditKind`] et le rang de chacune : ce qui
//! garde que l'épreuve des étiquettes (`labels`) les joue toutes. Séparée
//! du montage qui les joue, qui remplit seul son fichier.

use std::collections::BTreeSet;

use crate::editor::kind::EditKind;

/// Les cinquante-trois variantes.
pub(super) const ALL: [EditKind; 53] = [
    EditKind::AddTrack,
    EditKind::RemoveTrack,
    EditKind::RenameTrack,
    EditKind::SetMuted,
    EditKind::SetLocked,
    EditKind::SetTransition,
    EditKind::RemoveTransition,
    EditKind::AddLayer,
    EditKind::UpdateLayer,
    EditKind::RemoveLayer,
    EditKind::AddClip,
    EditKind::RemoveClip,
    EditKind::Link,
    EditKind::Unlink,
    EditKind::SetEnabled,
    EditKind::SetSpeed,
    EditKind::Insert,
    EditKind::Overwrite,
    EditKind::Split,
    EditKind::Trim,
    EditKind::RippleDelete,
    EditKind::Lift,
    EditKind::Extract,
    EditKind::MoveClip,
    EditKind::Slip,
    EditKind::Slide,
    EditKind::AddMarker,
    EditKind::RemoveMarker,
    EditKind::AddRegion,
    EditKind::RemoveRegion,
    EditKind::SplitAll,
    EditKind::RippleDeleteClips,
    EditKind::LiftClips,
    EditKind::SetVolume,
    EditKind::SetSound,
    EditKind::SetTransform,
    EditKind::SetColor,
    EditKind::Batch,
    EditKind::SetSolo,
    EditKind::SetPan,
    EditKind::SetDuck,
    EditKind::SetMotion,
    EditKind::SetReverse,
    EditKind::SetRamp,
    EditKind::SetVideoEffects,
    EditKind::SetSynthetic,
    EditKind::SetMaster,
    EditKind::SetGuide,
    EditKind::SetExtensionEffects,
    EditKind::Annex,
    EditKind::SetStabilization,
    EditKind::Nest,
    EditKind::Unnest,
];

/// Le rang de `kind` dans [`ALL`] : un second `match` sans joker, seul
/// moyen de tenir que la liste les porte toutes. Le compilateur garde que
/// chaque variante a un rang, le test que chaque rang est dans la liste.
#[expect(
    clippy::too_many_lines,
    reason = "une table, une ligne par variante : la découper rendrait le joker qu'elle refuse"
)]
const fn rank(kind: EditKind) -> usize {
    match kind {
        EditKind::AddTrack => 0,
        EditKind::RemoveTrack => 1,
        EditKind::RenameTrack => 2,
        EditKind::SetMuted => 3,
        EditKind::SetLocked => 4,
        EditKind::SetTransition => 5,
        EditKind::RemoveTransition => 6,
        EditKind::AddLayer => 7,
        EditKind::UpdateLayer => 8,
        EditKind::RemoveLayer => 9,
        EditKind::AddClip => 10,
        EditKind::RemoveClip => 11,
        EditKind::Link => 12,
        EditKind::Unlink => 13,
        EditKind::SetEnabled => 14,
        EditKind::SetSpeed => 15,
        EditKind::Insert => 16,
        EditKind::Overwrite => 17,
        EditKind::Split => 18,
        EditKind::Trim => 19,
        EditKind::RippleDelete => 20,
        EditKind::Lift => 21,
        EditKind::Extract => 22,
        EditKind::MoveClip => 23,
        EditKind::Slip => 24,
        EditKind::Slide => 25,
        EditKind::AddMarker => 26,
        EditKind::RemoveMarker => 27,
        EditKind::AddRegion => 28,
        EditKind::RemoveRegion => 29,
        EditKind::SplitAll => 30,
        EditKind::RippleDeleteClips => 31,
        EditKind::LiftClips => 32,
        EditKind::SetVolume => 33,
        EditKind::SetSound => 34,
        EditKind::SetTransform => 35,
        EditKind::SetColor => 36,
        EditKind::Batch => 37,
        EditKind::SetSolo => 38,
        EditKind::SetPan => 39,
        EditKind::SetDuck => 40,
        EditKind::SetMotion => 41,
        EditKind::SetReverse => 42,
        EditKind::SetRamp => 43,
        EditKind::SetVideoEffects => 44,
        EditKind::SetSynthetic => 45,
        EditKind::SetMaster => 46,
        EditKind::SetGuide => 47,
        EditKind::SetExtensionEffects => 48,
        EditKind::Annex => 49,
        EditKind::SetStabilization => 50,
        EditKind::Nest => 51,
        EditKind::Unnest => 52,
    }
}

#[test]
fn the_list_of_kinds_carries_every_variant_exactly_once() {
    let ranks: BTreeSet<usize> = ALL.into_iter().map(rank).collect();
    let all: BTreeSet<usize> = (0..ALL.len()).collect();
    assert_eq!(ranks, all, "une variante manque à la liste, ou s'y répète");
}
