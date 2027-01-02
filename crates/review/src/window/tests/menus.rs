//! La barre des menus sur la page Montage (SV-418, `window/menus.rs`,
//! `window/commands.rs`) : chaque entrée mène la logique de son bouton ou
//! de sa touche.
//!
//! Le projet et ses abscisses sont décrits dans `mouse.rs` : plans en
//! [0, 3), [3, 6) et [6, 9) s sur V1, voix en [1, 11) s. Une entrée se
//! nomme avec son raccourci, que le menu montre en regard.

use egui::{Key, Modifiers, vec2};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::export::ticked;
use super::mouse::{accepts, edits, on, press, release, span};
use super::screen::{calls, ranked};
use super::selection::{click, key, shown};
use super::{Mode, Shown, TestResult};
use crate::window::menus::Command;

/// Le menu `menu` ouvert, puis un clic sur son entrée `entry`, et la
/// réponse de l'écriture qui part peut-être.
pub(super) fn choose(shown: &mut Shown, menu: &str, entry: &str) -> TestResult {
    unfold(shown, menu);
    shown.harness.get_by_label(entry).click();
    shown.harness.step();
    shown.until_answered()
}

/// Le menu `menu` ouvert.
pub(super) fn unfold(shown: &mut Shown, menu: &str) {
    shown.harness.get_by_label(menu).click();
    shown.harness.run_steps(2);
}

/// Vrai si l'entrée `entry` du menu ouvert est grisée.
pub(super) fn grayed(shown: &Shown, entry: &str) -> bool {
    shown
        .harness
        .get_by_label(entry)
        .accesskit_node()
        .is_disabled()
}

/// Chaque menu s'ouvre sur ses entrées.
///
/// La mutation qu'elle tue, dans `window/menus.rs` : un menu jamais
/// dessiné.
#[test]
fn each_menu_opens_on_its_entries() -> TestResult {
    let mut shown = shown(accepts)?;
    let menus = [
        ("Fichier", "Exporter… Ctrl+E"),
        ("Édition", "Tout sélectionner Ctrl+A"),
        ("Affichage", "Ajuster la timeline Maj+Z"),
        ("Montage", "Poser l'entrée I"),
        ("Aide", "Raccourcis F1"),
    ];
    for (menu, entry) in menus {
        assert!(shown.harness.query_by_label(entry).is_none(), "{entry}");
        unfold(&mut shown, menu);
        assert!(shown.harness.query_by_label(entry).is_some(), "{entry}");
        shown.harness.key_press(Key::Escape);
        shown.harness.run_steps(2);
    }
    Ok(())
}

/// Édition › Annuler envoie un seul `timeline_undo`, comme le bouton.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : l'entrée qui
/// rétablit, ou n'envoie rien.
#[test]
fn edition_annuler_sends_one_timeline_undo() -> TestResult {
    fn undoable(method: &str, params: &Value) -> crate::client::tests::stub::Reply {
        ranked(
            method,
            params,
            &json!({ "history_position": 1, "next_undo": "move" }),
        )
    }
    let mut shown = shown(undoable)?;
    choose(&mut shown, "Édition", "Annuler Ctrl+Z")?;
    assert_eq!(calls(&shown, "timeline_undo"), [json!({})]);
    assert_eq!(calls(&shown, "timeline_redo"), Vec::<Value>::new());
    Ok(())
}

/// Sur un historique vide et sans clip choisi, l'édition qui écrirait est
/// grisée ; Tout sélectionner ne l'est pas.
///
/// La mutation qu'elle tue, dans `window/menus.rs` : une entrée toujours
/// active.
#[test]
fn edition_grays_what_has_nothing_to_act_on() -> TestResult {
    let mut shown = shown(accepts)?;
    unfold(&mut shown, "Édition");
    for entry in ["Annuler Ctrl+Z", "Couper Ctrl+X", "Coller Ctrl+V"] {
        assert!(grayed(&shown, entry), "{entry}");
    }
    assert!(!grayed(&shown, "Tout sélectionner Ctrl+A"));
    Ok(())
}

/// Fichier › Exporter… ouvre le panneau d'export, comme le bouton.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : l'entrée qui ne
/// demande rien à l'écran.
#[test]
fn fichier_exporter_opens_the_export_panel() -> TestResult {
    let mut shown = shown(accepts)?;
    unfold(&mut shown, "Fichier");
    shown.harness.get_by_label("Exporter… Ctrl+E").click();
    ticked(&mut shown, |shown| shown.shows("Lancer"))
}

/// Ctrl+A choisit chaque clip, et Suppr les retire tous d'un seul
/// `ripple_delete_clips`.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : Tout sélectionner
/// qui ne choisit que les clips d'une piste.
#[test]
fn ctrl_a_chooses_every_clip_and_delete_removes_them_at_once() -> TestResult {
    let mut shown = shown(accepts)?;
    key(&mut shown, Modifiers::COMMAND, Key::A)?;
    key(&mut shown, Modifiers::NONE, Key::Delete)?;
    let all = json!(["6", "7", "8", "9"]);
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": all });
    assert_eq!(edits(&shown), [scrap]);
    Ok(())
}

/// Ctrl+X retire plan2, et Ctrl+V le recolle : couper, c'est copier puis
/// retirer.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : Couper qui retire
/// sans copier.
#[test]
fn ctrl_x_removes_the_clip_and_keeps_it_to_paste() -> TestResult {
    let mut shown = shown(accepts)?;
    click(&mut shown, "plan2.mp4", Modifiers::NONE);
    key(&mut shown, Modifiers::COMMAND, Key::X)?;
    let scrap = json!({ "op": "ripple_delete_clips", "clip_ids": ["7"] });
    assert_eq!(edits(&shown), [scrap]);
    key(&mut shown, Modifiers::COMMAND, Key::V)?;
    assert_eq!(edits(&shown).len(), 2, "{:?}", edits(&shown));
    Ok(())
}

/// Affichage › Ajuster la timeline montre la voix entière, de 1 à 11 s,
/// après des zooms qui la faisaient déborder ; aucun appel.
///
/// La mutation qu'elle tue, dans `window/input.rs` : le cadrage jamais
/// appliqué, ou au plus petit cran.
#[test]
fn ajuster_la_timeline_shows_the_whole_timeline() -> TestResult {
    let mut shown = shown(accepts)?;
    // Trois crans : la colonne des pistes, plus large depuis SV-413, laisse
    // au quatrième le début de la voix hors de la vue.
    for _ in 0..3 {
        shown.harness.key_press(Key::Plus);
        shown.harness.step();
    }
    let width = shown.harness.ctx.content_rect().width();
    let zoomed = span(&shown, "voix.wav")?;
    assert!(zoomed.1 > width, "{zoomed:?}");
    unfold(&mut shown, "Affichage");
    shown
        .harness
        .get_by_label("Ajuster la timeline Maj+Z")
        .click();
    shown.harness.run_steps(2);
    let (start, end) = span(&shown, "voix.wav")?;
    assert!(start >= 0.0 && end <= width, "{start} {end} {width}");
    // Au cran suivant, la voix ne tient plus : c'est le plus grand qui
    // tient.
    shown.harness.key_press(Key::Plus);
    shown.harness.step();
    let closer = span(&shown, "voix.wav")?;
    assert!(closer.1 > width, "{closer:?} {width}");
    Ok(())
}

/// Fichier › Fermer le projet n'est offert que sous un studio, et y rend
/// la demande de retour à l'accueil.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : la demande jamais
/// rendue au studio.
#[test]
fn fermer_le_projet_asks_the_studio_for_the_welcome() -> TestResult {
    let mut shown = shown(accepts)?;
    unfold(&mut shown, "Fichier");
    assert!(grayed(&shown, "Fermer le projet Ctrl+W"));
    shown.harness.key_press(Key::Escape);
    window(&mut shown)?.welcome_back(Vec::new());
    choose(&mut shown, "Fichier", "Fermer le projet Ctrl+W")?;
    assert_eq!(
        window(&mut shown)?.take_leaving(),
        Some(Command::CloseProject)
    );
    Ok(())
}

/// Ctrl+W pendant une écriture demande confirmation ; confirmé, le retour
/// à l'accueil attend la réponse de l'écriture.
///
/// La mutation qu'elle tue, dans `window/commands.rs` : le projet fermé au
/// milieu de l'échange.
#[test]
fn ctrl_w_during_a_write_asks_and_waits_for_its_answer() -> TestResult {
    let mut shown = Shown::new(Mode::Serve, accepts)?;
    shown.until_shown("voix.wav")?;
    window(&mut shown)?.welcome_back(Vec::new());
    let from = on(&shown, "V1", 300.0)?;
    press(&mut shown, from, &[6.0, 12.0]);
    release(&mut shown, from + vec2(12.0, 0.0));
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::W);
    shown.harness.run_steps(2);
    assert!(shown.writing(), "la réponse est arrivée avant Ctrl+W");
    assert!(shown.shows("Une écriture est en cours"));
    shown
        .harness
        .get_by_label("Fermer après l'écriture")
        .click();
    shown.harness.step();
    assert_eq!(window(&mut shown)?.take_leaving(), None);
    shown.until_answered()?;
    assert_eq!(
        window(&mut shown)?.take_leaving(),
        Some(Command::CloseProject)
    );
    Ok(())
}

/// Sur un écran bas, le menu Montage s'ouvre sous la barre et défile
/// jusqu'à sa dernière entrée, au lieu de monter sur la barre et de perdre
/// son bas (SV-546).
///
/// La mutation qu'elle tue, dans `window/menus/montage.rs` : le menu sans
/// sa place bornée.
#[test]
fn the_montage_menu_scrolls_below_the_bar_on_a_low_screen() -> TestResult {
    let mut shown = shown(accepts)?;
    let bar = shown.harness.get_by_label("Montage").rect().bottom();
    unfold(&mut shown, "Montage");
    let first = shown.harness.get_by_label("Couper à la tête de lecture S");
    assert!(
        first.rect().top() >= bar,
        "{:?} sur la barre {bar}",
        first.rect()
    );
    let last = "Faire coulisser d'une image à droite Alt+.";
    shown.harness.get_by_label(last).scroll_to_me();
    shown.harness.run_steps(4);
    let screen = shown.harness.ctx.content_rect();
    let rect = shown.harness.get_by_label(last).rect();
    assert!(screen.contains_rect(rect), "{rect:?} hors de {screen:?}");
    Ok(())
}

/// La fenêtre du harnais.
fn window(shown: &mut Shown) -> Result<&mut crate::window::Window, String> {
    let window = shown.harness.state_mut().as_mut();
    window.ok_or_else(|| "aucune fenêtre".to_owned())
}
