//! Les titres sur la fenêtre jointe au serveur partagé (SV-351) : `Titre`
//! pose un calque à la tête de lecture, l'inspecteur en change le texte, la
//! souris le déplace, `Retirer` le retire, et « Annuler » défait chaque
//! écriture. Chaque attendu vient de la session de l'agent, jamais de la
//! fenêtre.
//!
//! Le projet est celui de `montage.rs` : sur la piste Titres, le calque
//! « Titre » de 0 à 2 s ; à 40 pixels par seconde depuis le repère de
//! l'instant zéro de la règle, sur [0, 80) pixels.
//!
//! La fenêtre dessine dans la police du poste, comme le binaire la pose :
//! un titre qu'elle pose part dans cette famille, que le serveur trouve
//! sur le même poste pour le rendre.

use egui::accesskit::Role;
use egui::{Key, Pos2, Rect, vec2};
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::hand::{press, release};
use super::patience::{answered, rendered};
use super::session::Session;
use super::shared::{Shared, open, pages};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage};

/// Le repère de la règle posé sur l'instant zéro ; le moniteur écrit le
/// même libellé au-dessus de l'image de zéro.
const ZERO: &str = "00:00:00.000";

/// Un calque que l'agent relit : son texte, son début et sa durée, en
/// `"num/den"`.
type Read = (String, String, String);

/// Chaque calque que l'agent relit par `timeline_inspect`.
fn layers(agent: &mut Session) -> Outcome<Vec<Read>> {
    let (timeline, _) = pages(agent)?;
    let mut read = Vec::new();
    for page in &timeline {
        for layer in page["layers"].as_array().ok_or("calques absents")? {
            let text = |value: &serde_json::Value| value.as_str().map(str::to_owned);
            let field = (
                text(&layer["content"]),
                text(&layer["range"]["start"]),
                text(&layer["range"]["duration"]),
            );
            match field {
                (Some(content), Some(start), Some(duration)) => {
                    read.push((content, start, duration));
                }
                _ => return Err(format!("calque illisible : {layer}").into()),
            }
        }
    }
    Ok(read)
}

/// Un calque attendu, écrit à la main.
fn layer(content: &str, start: &str, duration: &str) -> Read {
    (content.to_owned(), start.to_owned(), duration.to_owned())
}

/// Le repère de la règle en zéro : le plus bas des deux nœuds qui le
/// nomment, la règle étant sous le moniteur.
pub fn ruler_zero(shown: &Shown) -> Outcome<Rect> {
    let nodes = shown.harness.query_all_by_label(ZERO);
    let lowest = nodes.max_by(|a, b| a.rect().top().total_cmp(&b.rect().top()));
    Ok(lowest.ok_or("repère 0 absent")?.rect())
}

/// Le point `x` pixels après le bord gauche du temps, sur la piste Titres :
/// la rangée que nomme le plus à gauche des nœuds « Titres », l'inspecteur
/// le disant aussi à droite.
fn on_titles(shown: &Shown, x: f32) -> Outcome<Pos2> {
    let nodes = shown.harness.query_all_by_label("Titres");
    let name = nodes.min_by(|a, b| a.rect().left().total_cmp(&b.rect().left()));
    let row = name.ok_or("piste Titres absente")?.rect();
    Ok(Pos2::new(ruler_zero(shown)?.left() + x, row.center().y))
}

/// Un clic en `at`, puis les images où ce qu'il demande part et revient.
fn click_at(shown: &mut Shown, at: Pos2) -> TestResult {
    press(shown, at, &[]);
    release(shown, at);
    answered(shown)
}

/// Un clic sur le bouton `label`, puis la réponse de l'écriture qu'il fait
/// partir.
pub fn button(shown: &mut Shown, label: &str) -> TestResult {
    let node = shown.harness.get_by_role_and_label(Role::Button, label);
    node.click();
    shown.harness.step();
    answered(shown)
}

/// Le champ `label` de l'inspecteur vidé, `text` tapé à sa place, Entrée,
/// puis la réponse de l'écriture.
pub fn retype(shown: &mut Shown, label: &str, text: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    let typed = shown
        .harness
        .get_by_label(label)
        .value()
        .unwrap_or_default();
    for key in [Key::Backspace, Key::Delete] {
        for _ in typed.chars() {
            shown.harness.key_press(key);
        }
    }
    shown.harness.step();
    shown.harness.get_by_label(label).type_text(text);
    shown.harness.step();
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    answered(shown)
}

/// Le serveur partagé du projet de test, ouvert par l'agent, et la fenêtre
/// jointe sur un écran large, qui le montre.
fn joined(site: &Site, runtime: &Bounded) -> Outcome<(Shared, Session, Shown)> {
    let shared = Shared::start(site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    let mut shown = shared.wide_window(runtime, site.project())?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    Ok((shared, agent, shown))
}

/// LE CRITÈRE : la tête de lecture posée à 2 s d'un clic dans la règle,
/// `Titre` pose un calque que l'agent relit de 2 s à 5 s, au texte
/// « Titre » ; choisi d'un clic, son texte changé dans l'inspecteur est
/// relu changé ; deux « Annuler » défont les deux écritures, l'agent
/// relisant à chaque pas l'état d'avant.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/write/request.rs` :
/// le texte d'un `update` écrit sous le champ `text`, que le serveur refuse ;
/// l'agent relit alors « Titre » là où il attend « Bonjour ».
#[test]
fn titre_at_two_seconds_is_reread_by_the_agent_and_each_undo_takes_back_a_write() -> TestResult {
    let site = Site::new("partage-titre")?;
    if !montage::write(&site, "titre_at_two_seconds_is_reread_by_the_agent")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let ruler = ruler_zero(&shown)?;
    click_at(&mut shown, ruler.left_center() + vec2(80.0, 0.0))?;
    button(&mut shown, "Titre")?;
    let opening = layer("Titre", "0/1", "2/1");
    let posed = [opening.clone(), layer("Titre", "2/1", "3/1")];
    assert_eq!(layers(&mut agent)?, posed);
    let posed_title = on_titles(&shown, 140.0)?;
    click_at(&mut shown, posed_title)?;
    retype(&mut shown, "Texte", "Bonjour")?;
    let changed = [opening.clone(), layer("Bonjour", "2/1", "3/1")];
    assert_eq!(layers(&mut agent)?, changed);
    button(&mut shown, "Annuler")?;
    assert_eq!(layers(&mut agent)?, posed);
    button(&mut shown, "Annuler")?;
    assert_eq!(layers(&mut agent)?, [opening]);
    let received = shared.received(&["text_layer_edit", "timeline_undo"]);
    assert_eq!(received, [2, 2]);
    rendered(&shared, &mut shown)
}

/// « Titre », tiré par son corps de 40 pixels, est relu par l'agent de
/// 1 s à 3 s ; choisi, `Retirer` le retire, et l'agent n'en relit plus
/// aucun.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/write/request.rs` :
/// un intervalle écrit par sa fin, `end` pour `duration`, que le serveur
/// refuse, à la relecture de la garde comme à l'écriture ; « Titre » n'est
/// pas déplacé.
#[test]
fn a_title_dragged_then_removed_is_reread_so_by_the_agent() -> TestResult {
    let site = Site::new("partage-titre-glisse")?;
    if !montage::write(&site, "a_title_dragged_then_removed")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    let from = on_titles(&shown, 40.0)?;
    press(&mut shown, from, &[20.0, 40.0]);
    release(&mut shown, from + vec2(40.0, 0.0));
    answered(&mut shown)?;
    assert_eq!(layers(&mut agent)?, [layer("Titre", "1/1", "2/1")]);
    let dragged_title = on_titles(&shown, 80.0)?;
    click_at(&mut shown, dragged_title)?;
    button(&mut shown, "Retirer")?;
    assert_eq!(layers(&mut agent)?, Vec::<Read>::new());
    assert_eq!(shared.received(&["text_layer_edit"]), [2]);
    rendered(&shared, &mut shown)
}
