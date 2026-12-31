//! Le fondu qu'un glissé pose sous Alt, tel que l'aperçu le montre
//! pendant le geste (SV-242) ; celui que le menu du clic droit ou Ctrl+T
//! posent ou retirent d'un seul appel (SV-400).
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : la coupe de
//! 3 s porte un fondu d'une demi-seconde, sur [110, 130) pixels, et celle
//! de 6 s un autre, sur [230, 250).

use egui::accesskit::Role;
use egui::{Event, Key, Modifiers, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::export::unfolded;
use super::keyed::click_at;
use super::mouse::{accepts, asked, edits, on, origin, press, quiet, release};
use super::selection::{click, from_menu, key, shown};
use super::{Mode, Shown, TestResult};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::served;

/// L'emprise de chaque fondu que la rangée de `lane` dessine, depuis le
/// bord gauche du temps, de gauche à droite, au centième de pixel.
fn fades(shown: &Shown, lane: &str) -> Result<Vec<(f32, f32)>, String> {
    let origin = origin(shown)?;
    let name = shown.harness.query_by_label(lane).ok_or("piste absente")?;
    let row = name.parent().ok_or("piste sans rangée")?;
    let hundredth = |x: f32| ((x - origin) * 100.0).round() / 100.0;
    let mut spans: Vec<(f32, f32)> = row
        .query_all_by_role(Role::Unknown)
        .map(|fade| {
            (
                hundredth(fade.rect().left()),
                hundredth(fade.rect().right()),
            )
        })
        .collect();
    spans.sort_by(|a, b| a.0.total_cmp(&b.0));
    Ok(spans)
}

/// Alt tenu, un appui sur le bord d'entrée de plan2, la coupe de 3 s, qui
/// porte déjà un fondu d'une demi-seconde ; le pointeur mené à 8 pixels,
/// pour qu'egui décide le glissé, puis revenu à 6 : la moitié vaut 6
/// pixels, 3,6 trames, posées sur 4, et le fondu proposé dure 1/3 s, sur
/// [17/6, 19/6) s, [113,33 ; 126,67) pixels. L'aperçu le dessine à la
/// place de celui de la coupe, que `set_transition` remplace : V1 montre
/// ce fondu et celui de 6 s, rien d'autre. Le relâchement le propose.
///
/// La mutation qu'elle tue, dans `window/preview.rs` : le fondu de la
/// coupe gardé sous celui de l'aperçu, qui en dessine trois et ne montre
/// pas le raccourcissement.
#[test]
fn a_fade_laid_on_a_cut_that_has_one_replaces_it_in_the_preview() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    assert_eq!(fades(&shown, "V1")?, [(110.0, 130.0), (230.0, 250.0)]);
    let from = on(&shown, "V1", 121.0)?;
    shown.harness.event(Event::ModifiersChanged(Modifiers::ALT));
    press(&mut shown, from, &[8.0, 6.0]);
    assert_eq!(fades(&shown, "V1")?, [(113.33, 126.67), (230.0, 250.0)]);
    release(&mut shown, from + vec2(6.0, 0.0));
    shown
        .harness
        .event(Event::ModifiersChanged(Modifiers::NONE));
    shown.until_answered()?;
    let fade = json!({ "op": "set_transition", "track_id": "4", "at": "3/1",
                       "kind": "cross_fade", "duration": "1/3" });
    assert_eq!(edits(&shown), [fade]);
    Ok(())
}

/// Le projet de test sans fondu : ses coupes de 3 s et 6 s sont nues.
fn bare(method: &str, params: &Value) -> Reply {
    match params["name"].as_str() {
        Some("timeline_inspect") => served(|page| page["transitions"] = json!([])),
        _ => accepts(method, params),
    }
}

/// Le fondu enchaîné par défaut, une demi-seconde, sur la coupe `at` de V1.
fn cross_fade(at: &str) -> Value {
    json!({
        "op": "set_transition", "track_id": "4", "at": at,
        "kind": "cross_fade", "duration": "1/2",
    })
}

/// LE CRITÈRE : « Retirer le fondu avec le précédent », du menu de plan2,
/// retire d'un seul `remove_transition` le fondu de la coupe de 3 s.
///
/// La mutation qu'elle tue, dans `domain/edit/fades.rs` : un fondu reposé
/// par-dessus celui que la coupe porte.
#[test]
fn the_menu_takes_off_the_fade_its_cut_carries() -> TestResult {
    let mut shown = shown(accepts)?;
    from_menu(
        &mut shown,
        "plan2.mp4",
        "Retirer le fondu avec le précédent",
    )?;
    let unfade = json!({ "op": "remove_transition", "track_id": "4", "at": "3/1" });
    assert_eq!(edits(&shown), [unfade]);
    Ok(())
}

/// LE CRITÈRE : sur la coupe nue de 6 s, « Fondu enchaîné avec le
/// suivant », du menu de plan2, pose d'un seul `set_transition` le fondu
/// par défaut.
///
/// La mutation qu'elle tue, dans `window/grip/menu.rs` : les deux bords
/// confondus, le fondu posé sur la coupe de 3 s.
#[test]
fn the_menu_lays_a_half_second_cross_fade_on_a_bare_cut() -> TestResult {
    let mut shown = shown(bare)?;
    from_menu(&mut shown, "plan2.mp4", "Fondu enchaîné avec le suivant")?;
    assert_eq!(edits(&shown), [cross_fade("6/1")]);
    Ok(())
}

/// Plan1 commence la piste : son menu n'offre de fondu qu'avec le suivant.
#[test]
fn a_clip_edge_without_neighbour_offers_no_fade() -> TestResult {
    let mut shown = shown(bare)?;
    shown.harness.get_by_label("plan1.mp4").click_secondary();
    shown.harness.step();
    shown.harness.step();
    assert!(shown.shows("Fondu enchaîné avec le suivant"));
    assert!(!shown.shows("Fondu enchaîné avec le précédent"));
    Ok(())
}

/// LE CRITÈRE : plan2 choisi, la tête de lecture sur la coupe de 6 s,
/// Ctrl+T pose le fondu par défaut d'un seul appel.
///
/// La mutation qu'elle tue : Ctrl+T qui lit la coupe ailleurs qu'à la tête
/// de lecture.
#[test]
fn command_t_fades_the_cut_under_the_playhead() -> TestResult {
    let mut shown = shown(bare)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    click_at(&mut shown, None, 240.0)?;
    key(&mut shown, Modifiers::COMMAND, Key::T)?;
    assert_eq!(edits(&shown), [cross_fade("6/1")]);
    Ok(())
}

/// Ctrl+T hors d'une coupe, la tête de lecture en 7,5 s dans plan3, ou
/// sous un champ de texte : aucun appel.
#[test]
fn command_t_writes_nothing_off_a_cut_or_while_typing() -> TestResult {
    let mut shown = shown(bare)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    click_at(&mut shown, None, 300.0)?;
    key(&mut shown, Modifiers::COMMAND, Key::T)?;
    click_at(&mut shown, None, 240.0)?;
    unfolded(&mut shown)?;
    shown
        .harness
        .get_by_role_and_label(egui::accesskit::Role::TextInput, "Fichier")
        .focus();
    shown.harness.step();
    let before = asked(&shown);
    key(&mut shown, Modifiers::COMMAND, Key::T)?;
    assert!(quiet(&shown), "une écriture partie");
    assert_eq!(asked(&shown) - before, 0);
    assert_eq!(edits(&shown), Vec::<Value>::new());
    Ok(())
}
