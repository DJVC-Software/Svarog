//! La table des noms d'opérations (ADR 0007) : une variante d'[`EditKind`],
//! une chaîne `snake_case` stable.
//!
//! Le `match` n'a pas de joker, pour la même raison que la table des codes
//! d'erreur : une variante nouvelle ne compile pas sans son nom. Le nom est
//! un contrat avec l'agent, et renommer une variante du domaine ne le
//! change pas.
//!
//! Les vingt-trois opérations que `timeline_edit` expose rendent ici,
//! caractère pour caractère, la valeur de son champ `op` : l'agent lit dans
//! `undone` le mot qu'il a écrit dans `op`. Les trois gestes de SV-274 —
//! `split_all`, `ripple_delete_clips`, `lift_clips` — y sont un nom chacun,
//! comme un pas chacun : `undone` en porte un par geste défait, quel que
//! soit le nombre de pistes coupées ou de clips retirés. Le lot de SV-403
//! de même : `batch`, une fois, quelles que soient ses opérations. Le résumé de
//! `timeline_inspect` nomme par la même table la prochaine opération à
//! défaire et à refaire (SV-269) : le nom lu avant le retour est celui que
//! le retour rend.
//!
//! **Deux formes portent plusieurs variantes** (SV-272), et chacune de ses
//! variantes porte le nom de la forme : `set_track` joue
//! [`EditKind::RenameTrack`], [`EditKind::SetMuted`] ou
//! [`EditKind::SetLocked`] selon le champ que l'appel porte, `set_clip`
//! [`EditKind::SetEnabled`] ou [`EditKind::SetSpeed`]. `undone` dit donc
//! la forme défaite, non le réglage : c'est le mot que l'agent a écrit, et
//! `timeline_inspect` relit l'état. Les trois de la piste se nommaient
//! `rename_track`, `set_muted` et `set_locked` avant que `set_track` ne
//! les publie : aucun outil ne les atteignait, aucun agent ne les a lus.
//! `set_marker` nomme de même [`EditKind::AddMarker`] : la forme pose un
//! marqueur, et `add_marker` n'a jamais été lu.
//!
//! Les trois opérations des calques se nomment du nom de l'outil sans
//! `_edit`, suivi de la valeur de son champ `op` : `text_layer_create`,
//! `text_layer_update`, `text_layer_delete` pour `text_layer_edit`
//! (SV-145). `create` seul serait ambigu dans `undone` dès qu'un second
//! outil aura un `op: "create"`. `add_layer` n'a jamais été lu par un
//! agent — aucun outil ne l'atteignait — et devient `text_layer_create`
//! sans rompre de contrat.
//!
//! Les quatre autres nomment des opérations du domaine qu'aucun outil
//! n'atteint encore — poser et retirer un clip sans ripple, une région —,
//! et qui peuvent pourtant déjà se trouver dans un historique.

use svarog_timeline::EditKind;

/// Le nom de `kind` dans la réponse des deux outils et au résumé de
/// `timeline_inspect`.
#[expect(
    clippy::too_many_lines,
    reason = "une table, une ligne par sorte d'édition : le compilateur les veut toutes, la découper \
              ferait perdre ce contrôle à l'une des moitiés"
)]
pub(in crate::tools::timeline) const fn name(kind: EditKind) -> &'static str {
    match kind {
        // Les vingt-trois de `timeline_edit`, dans l'ordre de son énumération.
        EditKind::Insert => "insert",
        EditKind::Overwrite => "overwrite",
        EditKind::Split => "split",
        EditKind::Trim => "trim",
        EditKind::MoveClip => "move",
        EditKind::Slip => "slip",
        EditKind::Slide => "slide",
        EditKind::RippleDelete => "ripple_delete",
        EditKind::Lift => "lift",
        EditKind::Extract => "extract",
        EditKind::AddTrack => "add_track",
        EditKind::RemoveTrack => "remove_track",
        EditKind::SetTransition => "set_transition",
        EditKind::RemoveTransition => "remove_transition",
        EditKind::RenameTrack
        | EditKind::SetMuted
        | EditKind::SetLocked
        | EditKind::SetVolume
        | EditKind::SetSolo
        | EditKind::SetPan
        | EditKind::SetDuck
        | EditKind::SetSynthetic
        | EditKind::SetGuide => "set_track",
        EditKind::SetEnabled
        | EditKind::SetSpeed
        | EditKind::SetSound
        | EditKind::SetTransform
        | EditKind::SetColor
        | EditKind::SetMotion
        | EditKind::SetReverse
        | EditKind::SetRamp
        | EditKind::SetVideoEffects
        | EditKind::SetExtensionEffects
        | EditKind::SetStabilization => "set_clip",
        EditKind::Link => "link",
        EditKind::Unlink => "unlink",
        EditKind::Nest => "nest",
        EditKind::Unnest => "unnest",
        EditKind::AddMarker => "set_marker",
        EditKind::RemoveMarker => "remove_marker",
        EditKind::SplitAll => "split_all",
        EditKind::RippleDeleteClips => "ripple_delete_clips",
        EditKind::LiftClips => "lift_clips",
        EditKind::Batch => "batch",
        EditKind::SetMaster => "master_set",
        // Les trois de `text_layer_edit` : `create`, `update`, `delete`.
        EditKind::AddLayer => "text_layer_create",
        EditKind::UpdateLayer => "text_layer_update",
        EditKind::RemoveLayer => "text_layer_delete",
        // La recette d'un média généré, réglée par `media_import` (SV-513).
        EditKind::Annex => "media_recipe",
        // Ce qu'aucun outil n'écrit encore.
        EditKind::AddClip => "add_clip",
        EditKind::RemoveClip => "remove_clip",
        EditKind::AddRegion => "add_region",
        EditKind::RemoveRegion => "remove_region",
    }
}
