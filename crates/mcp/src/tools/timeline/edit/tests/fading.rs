//! Fondre : `set_transition`, `remove_transition`.
//!
//! Chaque test pose par l'outil et relit par `timeline_inspect` : ce que
//! l'agent écrit et ce qu'il relit sont les deux bouts du contrat, et une
//! réponse qui aboutit ne dit rien de ce que la timeline garde.
//!
//! La coupe de `simple_cut` est en 2 s, entre un clip de 2 s et un clip de
//! 3 s ; la plus longue transition qu'elle admette dure donc 2 s.

use serde_json::{Value, json};
use svarog_timeline::fixtures;

use super::{TestResult, cut, edit, editing, first_track, page};

mod refusals;

/// Les formes de fondu que la page rend, dans l'ordre des coupes.
fn kinds(page: &Value) -> Vec<Value> {
    page["transitions"]
        .as_array()
        .into_iter()
        .flatten()
        .map(|transition| transition["kind"].clone())
        .collect()
}

/// L'unique transition de la page, ou de quoi dire qu'il n'y en a pas.
fn only(page: &Value) -> Result<Value, Box<dyn std::error::Error>> {
    let transitions = page["transitions"]
        .as_array()
        .ok_or_else(|| format!("liste des transitions absente : {page}"))?;
    match transitions.as_slice() {
        [transition] => Ok(transition.clone()),
        other => Err(format!("{} transition(s) : {page}", other.len()).into()),
    }
}

/// Le fondu posé par l'outil se relit sur la coupe qu'il nommait, sous la
/// durée qu'il portait.
///
/// L'instant est celui de la coupe, non celui d'un bord de l'emprise : une
/// pose en `at + duration` réussirait ici sur `simple_cut` sans cet
/// oracle-là — il n'y a qu'une coupe, et la lire sans la nommer ne
/// prouverait rien.
#[test]
fn a_fade_posed_by_the_tool_is_read_back_by_the_inspector() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let response = edit(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": track,
            "at": "2/1",
            "kind": "cross_fade",
            "duration": "1/2",
        }),
    )?;
    // Une transition n'a pas d'identifiant : la coupe la nomme.
    assert_eq!(response["created_clip_ids"], json!([]), "{response}");
    assert_eq!(response["created_track_ids"], json!([]), "{response}");
    // Un fondu ne change pas la durée : l'emprise est à cheval sur la
    // coupe, elle n'ajoute ni ne retranche de piste.
    assert_eq!(response["duration"], json!("5/1"), "{response}");
    assert_eq!(response["history_position"], json!(1), "{response}");

    let posed = only(&page(&editor)?)?;
    assert_eq!(posed["track_id"], json!(track), "{posed}");
    assert_eq!(posed["at"], json!("2/1"), "{posed}");
    assert_eq!(posed["kind"], json!("cross_fade"), "{posed}");
    assert_eq!(posed["duration"], json!("1/2"), "{posed}");
    Ok(())
}

/// Les mots de toutes les formes, écrits à la main : les trois fondus,
/// puis la bibliothèque (SV-444).
const WORDS: [&str; 23] = [
    "cross_fade",
    "dip_to_black",
    "dip_to_white",
    "wipe_from_left",
    "wipe_from_right",
    "wipe_from_top",
    "wipe_from_bottom",
    "slide_from_left",
    "slide_from_right",
    "slide_from_top",
    "slide_from_bottom",
    "push_from_left",
    "push_from_right",
    "push_from_top",
    "push_from_bottom",
    "zoom_in",
    "circle_open",
    "circle_close",
    "dissolve",
    "blur",
    "pixelize",
    "curtain_horizontal",
    "curtain_vertical",
];

/// Chaque forme posée se relit sous le mot même qu'elle portait.
///
/// C'est le seul test qui fasse des deux tables de formes un seul contrat :
/// celle de l'entrée (`params/fade.rs`) et celle de la sortie (`items.rs`).
/// `every_transition_kind_reads_in_snake_case` écrit la valeur du domaine
/// directement dans la timeline et ne garde donc que la seconde ; un
/// `DipToBlack => TransitionKind::DipToWhite` à l'entrée compile, passe le
/// `match` sans joker, et ne tombe qu'ici.
#[test]
fn every_transition_kind_posed_reads_back_under_the_word_it_was_posed_with() -> TestResult {
    // Vingt-quatre clips d'une seconde : une coupe par seconde, de 1 à 23 s.
    let (mut editor, catalog) = editing(fixtures::large(24)?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    for (at, kind) in (1..).zip(WORDS) {
        edit(
            &mut editor,
            &catalog,
            json!({
                "op": "set_transition",
                "track_id": track,
                "at": format!("{at}/1"),
                "kind": kind,
                "duration": "1/2",
            }),
        )?;
    }
    let page = page(&editor)?;
    let words: Vec<Value> = WORDS.iter().map(|word| json!(word)).collect();
    assert_eq!(kinds(&page), words, "{page}");
    Ok(())
}

/// Reposer le même fondu n'écrit rien ; le retrait l'emporte ; un second
/// retrait sur la coupe devenue nue n'écrit rien non plus.
///
/// Le premier rang stagnant est le **prix nommé** du refus de rendre la
/// transition remplacée (`fade.rs`) : la réponse d'une repose identique est
/// alors indiscernable d'un non-écrit, et seul `timeline_inspect` sépare
/// les deux cas — d'où la relecture au milieu. Le domaine ne garde pas
/// d'inverse d'un remplacement qui ne change rien (`editor/cuts.rs`).
///
/// L'asymétrie du retrait est voulue : une piste inventée est un refus
/// (`fading/refusals.rs`), une coupe nue est un état que l'agent peut
/// ignorer sans se tromper, et le rang stagnant le lui apprend.
#[test]
fn reposing_the_same_fade_and_removing_a_bare_cut_both_write_nothing() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    let posed = json!({
        "op": "set_transition",
        "track_id": track,
        "at": "2/1",
        "kind": "cross_fade",
        "duration": "1/2",
    });
    let bare = json!({ "op": "remove_transition", "track_id": track, "at": "2/1" });
    assert_eq!(
        edit(&mut editor, &catalog, posed.clone())?["history_position"],
        json!(1)
    );
    let first = only(&page(&editor)?)?;

    let reposed = edit(&mut editor, &catalog, posed)?;
    assert_eq!(reposed["history_position"], json!(1), "{reposed}");
    assert_eq!(only(&page(&editor)?)?, first, "le fondu a changé");

    let removed = edit(&mut editor, &catalog, bare.clone())?;
    assert_eq!(removed["history_position"], json!(2), "{removed}");
    let page = page(&editor)?;
    assert_eq!(page["transitions"], json!([]), "{page}");

    // La coupe est nue : le domaine n'a rien à retirer, donc rien à
    // défaire, et le rang ne bouge plus.
    let again = edit(&mut editor, &catalog, bare)?;
    assert_eq!(again["history_position"], json!(2), "{again}");
    Ok(())
}

/// Le fondu posé par l'outil entre à l'historique : un retour le retire,
/// un refait le remet.
///
/// C'est ce qui sépare `Editor::set_transition` de `Track::set_transition` :
/// la seconde écrit la même chose sur la même piste, et rien ne se
/// défait — le rang resterait à zéro et le retour emporterait l'écriture
/// d'avant.
#[test]
fn an_undo_takes_the_fade_back_and_a_redo_puts_it_back() -> TestResult {
    let (mut editor, catalog) = editing(cut()?)?;
    let track = serde_json::to_value(first_track(&editor)?)?.to_string();
    edit(
        &mut editor,
        &catalog,
        json!({
            "op": "set_transition",
            "track_id": track,
            "at": "2/1",
            "kind": "dip_to_black",
            "duration": "1/4",
        }),
    )?;
    let faded = only(&page(&editor)?)?;

    editor.undo()?;
    assert_eq!(editor.history_position(), 0);
    let bare = page(&editor)?;
    assert_eq!(bare["transitions"], json!([]), "{bare}");

    editor.redo()?;
    assert_eq!(only(&page(&editor)?)?, faded);
    Ok(())
}
