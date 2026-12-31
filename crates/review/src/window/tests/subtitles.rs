//! Les sous-titres sur la fenêtre attachée au bouchon (SV-354) : la langue
//! tapée sous les pistes et validée, les répliques à leur intervalle, et
//! la réplique qu'un clic choisit, que l'inspecteur montre. Ce que ses
//! champs validés écrivent est dans `corrections.rs`.
//!
//! Le bouchon rend, sous `fr`, « Bonjour. » d'une à deux secondes et « Au
//! revoir. » de trois à quatre, incrustées, en fins de ligne Windows ; puis,
//! une fois `subtitles_set` reçu, la première corrigée en « Salut. »
//! (`client/tests/captioning.rs`). À 40 pixels par seconde, elles tombent
//! sur [40, 80) et [120, 160) pixels depuis le bord gauche du temps.
//! Chaque attendu est écrit à la main depuis ces nombres.

use egui::Key;
use egui::accesskit::{Role, Toggled};
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::{Value, json};

use super::mouse::{asked, quiet, rect, span};
use super::titles::{choose, retype};
use super::{Seeing, Shown, TestResult};
use crate::client::tests::captioning::{got, subtitled};
use crate::client::tests::stub::Reply;
use crate::client::tests::writing::after;

/// L'abscisse au-delà de laquelle un nœud est dans l'inspecteur : le
/// panneau de droite de l'écran large, 280 points à l'ouverture.
const INSPECTOR: f32 = 1_300.0;

/// Les sous-titres français que l'agent a changés depuis la lecture de la
/// fenêtre : une réplique posée devant les deux qu'elle a lues.
const INSERTED: &str = concat!(
    "1\r\n00:00:00,000 --> 00:00:00,500\r\nAvant.\r\n\r\n",
    "2\r\n00:00:01,000 --> 00:00:02,000\r\nBonjour.\r\n\r\n",
    "3\r\n00:00:03,000 --> 00:00:04,000\r\nAu revoir.\r\n"
);

/// Le champ de la langue, sous le nom de la rangée.
fn field(shown: &Shown) -> egui_kittest::Node<'_> {
    shown
        .harness
        .get_by_role_and_label(Role::TextInput, "Sous-titres")
}

/// `language` tapée dans le champ de la rangée, puis Entrée.
pub(super) fn validate(shown: &mut Shown, language: &str) {
    field(shown).click();
    shown.harness.step();
    field(shown).type_text(language);
    shown.harness.step();
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
}

/// Les arguments de chaque appel de `tool` que le bouchon a reçu.
pub(super) fn arguments(shown: &Shown, tool: &str) -> Vec<Value> {
    let record = shown.stub.record();
    let named = |(_, params): &&(String, Value)| params["name"] == tool;
    let arguments = |(_, params): &(String, Value)| params["arguments"].clone();
    record
        .requests
        .iter()
        .filter(named)
        .map(arguments)
        .collect()
}

/// La fenêtre large, les sous-titres français lus.
fn read(script: Seeing) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide_seeing(script)?;
    // La piste, et non le média : l'écran large nomme celui-ci deux fois,
    // dans la liste et sur la timeline.
    shown.until_shown("Voix")?;
    validate(&mut shown, "fr");
    shown.until_shown("Bonjour.")?;
    Ok(shown)
}

/// La fenêtre large, les sous-titres français lus et « Bonjour. » choisie.
pub(super) fn chosen(script: Seeing) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = read(script)?;
    choose(&mut shown, "Bonjour.")?;
    Ok(shown)
}

/// LE CRITÈRE de la rangée, au bouchon : la langue validée part en un seul
/// `subtitles_get`, telle qu'elle est tapée, et chaque réplique se montre
/// sous les pistes, à son intervalle, son texte pour libellé.
///
/// La mutation qu'elle tue, dans `window/timeline.rs` : la rangée posée
/// en haut de la vue, sur la règle.
#[test]
fn a_validated_language_shows_each_cue_at_its_interval_under_the_lanes() -> TestResult {
    let mut shown = Shown::seeing(subtitled)?;
    shown.until_shown("voix.wav")?;
    validate(&mut shown, "fr");
    shown.until_shown("Bonjour.")?;
    assert_eq!(
        arguments(&shown, "subtitles_get"),
        [json!({ "language": "fr" })]
    );
    assert_eq!(span(&shown, "Bonjour.")?, (40.0, 80.0));
    assert_eq!(span(&shown, "Au revoir.")?, (120.0, 160.0));
    let below = rect(&shown, "Voix")?.bottom();
    let row = rect(&shown, "Bonjour.")?;
    assert!(row.top() >= below, "{row:?} au-dessus de Voix, {below}");
    Ok(())
}

/// Le champ montre la langue telle que le serveur l'écrit, une fois les
/// sous-titres lus ; vidé puis validé, il ne fait rien lire : aucune
/// réponse n'arrive dans le temps qu'une lecture partie aurait mis.
///
/// Les mutations qu'elle tue, dans `window/captions.rs` : le champ jamais
/// remis à la langue des sous-titres lus ; un champ vide qui fait lire.
#[test]
fn the_field_shows_the_language_as_the_server_wrote_it() -> TestResult {
    let mut shown = Shown::seeing(subtitled)?;
    shown.until_shown("voix.wav")?;
    validate(&mut shown, "FR");
    shown.until_shown("Bonjour.")?;
    shown.harness.step();
    assert_eq!(field(&shown).value().as_deref(), Some("fr"));
    field(&shown).click();
    shown.harness.step();
    for key in [Key::Backspace, Key::Delete] {
        for _ in "fr".chars() {
            shown.harness.key_press(key);
        }
    }
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    assert!(quiet(&shown), "une lecture partie d'un champ vide");
    assert_eq!(
        arguments(&shown, "subtitles_get"),
        [json!({ "language": "FR" })]
    );
    Ok(())
}

/// Une réplique choisie d'un clic : l'inspecteur montre sa langue, son
/// numéro, son texte, son début et sa fin, et le clic ne fait partir aucun
/// appel.
///
/// Les mutations qu'elle tue, dans `window/timeline.rs` : le clic sur une
/// réplique jamais remis à la main, l'inspecteur muet ; le clic qui relit
/// aussi la langue de la réplique.
#[test]
fn a_chosen_cue_shows_in_the_inspector_without_a_call() -> TestResult {
    let mut shown = read(subtitled)?;
    let before = asked(&shown);
    choose(&mut shown, "Bonjour.")?;
    assert!(quiet(&shown), "une réponse au clic");
    assert_eq!(asked(&shown), before);
    let value = |label| shown.harness.get_by_label(label).value();
    assert_eq!(value("Texte").as_deref(), Some("Bonjour."));
    assert_eq!(value("Début").as_deref(), Some("00:00:01.000"));
    assert_eq!(value("Fin").as_deref(), Some("00:00:02.000"));
    for label in ["fr", "1"] {
        let mut nodes = shown.harness.query_all_by_label(label);
        let inspected = nodes.any(|node| node.rect().left() > INSPECTOR);
        assert!(inspected, "{label} : {:?}", shown.harness.root());
    }
    Ok(())
}

/// `subtitles_get` rend les sous-titres que la fenêtre lit d'abord, puis,
/// à chaque lecture suivante, [`INSERTED`] : l'agent y a posé une réplique
/// entre-temps.
fn inserted(method: &str, params: &Value, seen: &[(String, Value)]) -> Reply {
    match params["name"].as_str() {
        Some("subtitles_get") if after(seen, "subtitles_get") => got(INSERTED),
        _ => subtitled(method, params, seen),
    }
}

/// « Au revoir. » choisie, puis sa correction, que la garde arrête :
/// l'agent a posé une réplique devant elle, et la relecture porte
/// « Bonjour. » à son rang. Le choix est oublié : ni le liseré ni
/// l'inspecteur ne passent à « Bonjour. », et aucun champ n'y reste à
/// retaper.
///
/// La mutation qu'elle tue, dans `window/grip/chosen.rs` : le choix gardé
/// sur toute relecture de sa langue.
#[test]
fn a_cue_the_agent_moved_to_another_rank_is_no_longer_chosen() -> TestResult {
    let mut shown = read(inserted)?;
    choose(&mut shown, "Au revoir.")?;
    retype(&mut shown, "Texte", "À bientôt.")?;
    shown.until_shown("Avant.")?;
    assert!(shown.shows("projet modifié"), "{:?}", shown.harness.root());
    assert_eq!(arguments(&shown, "subtitles_set"), Vec::<Value>::new());
    let field = shown.harness.query_by_label("Texte");
    assert!(field.is_none(), "{:?}", shown.harness.root());
    for cue in ["Avant.", "Bonjour.", "Au revoir."] {
        let toggled = shown.harness.get_by_label(cue).accesskit_node().toggled();
        assert_eq!(toggled, Some(Toggled::False), "{cue}");
    }
    Ok(())
}
