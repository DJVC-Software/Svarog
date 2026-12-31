//! Ce que les deux opérations du fondu refusent, et ce qu'elles laissent
//! passer.
//!
//! À part des douze autres (`tests/refusals.rs`) parce que le fondu a ses
//! propres juges : la coupe, la borne du plus court des deux clips, et une
//! piste que deux chemins différents peuvent déclarer inconnue. Le dernier
//! test n'est pas un refus mais son absence — l'état que le domaine
//! accepte et que le rendu refusera.

use serde_json::json;
use svarog_timeline::{Timecode, fixtures};

use super::super::{TestResult, cut, edit, editing, first_track, page, refusal};

/// Une transition plus longue que le plus court de ses deux clips est
/// refusée, et le refus porte la borne.
///
/// **La géométrie est choisie pour qu'aucune valeur ne puisse en remplacer
/// une autre.** Sur `simple_cut`, la coupe et la borne valent toutes deux
/// 2/1 : le message attendu y est le même qu'un `at` rendu à la place du
/// `max`, qu'un `max` pris sur le seul clip sortant, ou qu'une inversion
/// des deux champs dans le `#[error(…)]` du domaine — l'assertion ne
/// gardait alors que le code, pas la borne qu'elle annonce. Ici, `large(6)`
/// scindé en 13/4 donne deux coupes où la borne vaut 1/4 : en 3/1 le
/// sortant dure une seconde et l'entrant un quart, en 13/4 c'est
/// l'inverse. Aucune des deux bornes n'égale l'instant de sa coupe, et
/// `min(sortant, entrant)` réduit à l'un des deux côtés fait tomber l'une
/// ou l'autre.
///
/// La borne n'est lisible que dans le message — `transition_too_long` est
/// de celles dont `details` est nul (`error/timeline.rs`) —, si bien que
/// ces assertions-ci sont les seules du dépôt à la tenir au niveau de
/// l'outil. L'écart est consigné, non maquillé : remplir `details` ici ne
/// ferait tomber aucun test, et la table est partagée (SV-163).
///
/// Une frontière qui rabattrait la durée sur le maximum — la « correction
/// serviable » — ferait aboutir ces appels.
#[test]
fn a_fade_longer_than_the_shorter_clip_is_refused_with_its_bound() -> TestResult {
    let (mut editor, catalog) = editing(fixtures::large(6)?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    // La coupe se fabrique par l'outil qui la nomme ensuite. 16/5 s est la
    // quatre-vingtième trame : une coupe hors trame est refusée (SV-266).
    edit(
        &mut editor,
        &catalog,
        json!({ "op": "split", "track_id": track, "at": "16/5" }),
    )?;
    for (at, message) in [
        ("3/1", "transition en 3/1 s : durée au plus 1/5 s"),
        ("16/5", "transition en 16/5 s : durée au plus 1/5 s"),
    ] {
        let refused = refusal(
            &mut editor,
            &catalog,
            json!({
                "op": "set_transition",
                "track_id": track,
                "at": at,
                "kind": "cross_fade",
                "duration": "2/1",
            }),
        )?;
        assert_eq!(refused.code, "transition_too_long", "{at} : {refused:?}");
        assert_eq!(refused.message, message, "{at} : {refused:?}");
        assert_eq!(refused.details, None, "{at} : {refused:?}");
    }
    // Le rang est celui du seul `split` : aucun refus n'a été écrit.
    assert_eq!(editor.history_position(), 1, "un refus a été écrit");
    Ok(())
}

/// Poser un fondu sur une piste inventée est refusé, et le refus la nomme.
///
/// Le pendant du retrait, que le domaine refuse ici de lui-même :
/// `Editor::set_transition` cherche la piste avant la coupe. Sans ce
/// test-ci, `unknown_track` n'était atteint que par `remove_transition`,
/// dont le refus vient de la frontière — la liste des codes que `set`
/// atteint restait une affirmation de prose.
#[test]
fn setting_a_fade_on_an_unknown_track_is_refused_naming_it() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": "9999",
            "at": "2/1",
            "kind": "cross_fade",
            "duration": "1/2",
        }),
    )?;
    assert_eq!(refused.code, "unknown_track", "{refused:?}");
    let details = refused.details.ok_or("refus sans détails")?;
    assert_eq!(details["track"], json!("9999"), "{details}");
    assert_eq!(editor.history_position(), 0, "un refus a été écrit");
    Ok(())
}

/// Une durée plus courte qu'une trame **aboutit** : le rendu la refusera,
/// pas la pose.
///
/// Le second état posable et non rendable, à côté de la poignée manquante.
/// `check_transition` ne teste que le signe et le maximum, et ne connaît
/// aucune grille de trames ; c'est `compile/transitions.rs` qui rend
/// `TransitionShorterThanAFrame` sous la condition `duration < frame`. La
/// description du champ `duration` le dit, et ce test-ci est ce qui
/// l'empêche de mentir dans les deux sens : une frontière qui se mettrait
/// à juger la trame le ferait tomber, et une description qui cesserait de
/// nommer l'écart laisserait l'agent devant un rendu échoué sans cause
/// écrite.
///
/// La trame est dérivée de la cadence de la timeline, non recopiée : une
/// fixture qui passerait à une autre cadence ferait échouer la prémisse au
/// lieu de rendre l'assertion muette.
#[test]
fn a_fade_shorter_than_a_frame_is_posed_and_left_for_the_render_to_refuse() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let posed = Timecode::new(1, 100)?;
    let frame = Timecode::from_frames(1, editor.timeline().settings().frame_rate())?;
    assert!(
        posed < frame,
        "prémisse perdue : {posed:?} n'est plus en deçà de la trame {frame:?}"
    );
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": track,
            "at": "2/1",
            "kind": "cross_fade",
            "duration": serde_json::to_value(posed)?,
        }),
    )?;
    // Posé, et non avalé : le rang a bougé, et l'inspecteur relit la
    // durée sous-trame telle quelle.
    assert_eq!(response["history_position"], json!(1), "{response}");
    let page = page(&editor)?;
    assert_eq!(page["transitions"][0]["duration"], json!("1/100"), "{page}");
    Ok(())
}

/// Une durée de fondu **hors trame** aboutit, et c'est la seule durée de
/// l'outil qui le fasse.
///
/// SV-266 a posé la grille sur les positions, bornes, intervalles et
/// écarts de clip, et `EDIT_DESCRIPTION` le publie. La durée d'un fondu
/// n'en est pas : `Track::check_transition` ne juge que le signe et le
/// maximum, aucun `on_grid` n'est sur ce chemin, et le contrat de l'outil
/// nomme donc l'exception plutôt que de la généraliser. Ce test est ce qui
/// empêche la phrase publiée de redevenir fausse : le jour où la grille
/// descendra sur `D`, il tombera, et la phrase se corrigera avec lui.
///
/// **SV-284 est passé sans l'y faire descendre**, et c'est pourquoi ce
/// test reste vert sans changer d'une ligne : le ticket a calé l'emprise
/// **rendue** sur la trame (`render/compile/transitions/grid.rs`), non
/// la durée posée. Seule la description de `duration` a bougé, pour dire
/// ce que le rendu fait d'une durée hors trame.
///
/// La prémisse est dérivée de la cadence de la timeline, jamais recopiée :
/// une fixture qui passerait à une autre cadence ferait échouer la
/// vérification du « hors trame » au lieu de rendre l'assertion muette.
#[test]
fn a_fade_duration_off_the_frame_is_the_one_duration_the_tool_accepts() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    // Une demi-seconde : 12,5 trames à 25 i/s.
    let posed = Timecode::new(1, 2)?;
    let rate = editor.timeline().settings().frame_rate();
    assert!(
        posed.frames_at(rate).is_err(),
        "prémisse perdue : {posed:?} est sur la trame de {rate:?}"
    );
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": track,
            "at": "2/1",
            "kind": "cross_fade",
            "duration": serde_json::to_value(posed)?,
        }),
    )?;
    assert_eq!(response["history_position"], json!(1), "{response}");
    let page = page(&editor)?;
    assert_eq!(page["transitions"][0]["duration"], json!("1/2"), "{page}");
    Ok(())
}

/// L'instant est jugé avant la durée, et c'est le domaine qui juge les
/// deux.
///
/// `Track::check_transition` cherche la coupe d'abord : un instant qui
/// n'en est pas une rend `no_cut_at`, même quand la durée est vide. Le
/// jour où la frontière se pousserait un contrôle « `duration > 0` » à
/// elle, ce couple rendrait `empty_range` et ce test tomberait — c'est
/// tout ce qu'il garde.
#[test]
fn an_instant_that_is_not_a_cut_is_refused_before_the_duration_is_judged() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": track,
            "at": "1/1",
            "kind": "cross_fade",
            "duration": "0/1",
        }),
    )?;
    assert_eq!(refused.code, "no_cut_at", "{refused:?}");
    let details = refused.details.ok_or("refus sans détails")?;
    assert_eq!(details["track"], json!(track), "{details}");

    // La même durée sur une vraie coupe : c'est alors le second juge qui
    // parle, et le premier ne le masquait donc pas par hasard.
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": track,
            "at": "2/1",
            "kind": "cross_fade",
            "duration": "0/1",
        }),
    )?;
    assert_eq!(refused.code, "empty_range", "{refused:?}");
    Ok(())
}
/// Retirer un fondu d'une piste inventée est refusé, comme `remove_track`
/// l'est.
///
/// Le domaine ne refuse rien ici : `Editor::remove_transition` rend `None`
/// pour la piste inconnue comme pour la coupe nue. Sans la pré-lecture de
/// la frontière (`fade.rs`), cet appel aboutirait, rang stagnant, et
/// l'agent garderait un modèle faux de l'état.
#[test]
fn removing_from_an_unknown_track_is_refused_like_remove_track() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let refused = refusal(
        &mut editor,
        &catalog,
        json!({ "op": "remove_transition", "track_id": "9999", "at": "2/1" }),
    )?;
    assert_eq!(refused.code, "unknown_track", "{refused:?}");
    let details = refused.details.ok_or("refus sans détails")?;
    assert_eq!(details["track"], json!("9999"), "{details}");
    assert_eq!(editor.history_position(), 0, "un refus a été écrit");
    Ok(())
}
