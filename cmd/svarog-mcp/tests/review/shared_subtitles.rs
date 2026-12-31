//! Les sous-titres sur la fenêtre jointe au serveur partagé (SV-354) : la
//! langue tapée sous les pistes les fait lire, une réplique choisie se
//! corrige dans l'inspecteur, et le serveur juge ce qui s'écrit. Chaque
//! attendu vient de la session de l'agent, jamais de la fenêtre.
//!
//! Le projet est celui de `montage.rs` ; l'agent y attache [`SRT`] sous
//! `fr`, à côté du rendu, avant que la fenêtre ne le joigne.
//!
//! La fenêtre dessine dans la police du poste, comme le binaire la pose :
//! sans police, le harnais ne mesure aucun glyphe, et COMMAND+A ne
//! choisirait pas tout le texte d'un champ.

use std::time::Duration;

use egui::accesskit::Role;
use egui::{Key, Modifiers};
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_review::{Phase, SystemFont};

use super::author::Author;
use super::drawing::{said, told};
use super::session::Session;
use super::shared::{Shared, open};
use super::shown::Shown;
use super::{Bounded, Outcome, Site, TestResult, montage};

/// Les sous-titres que l'agent attache : une marque d'ordre d'octets, des
/// fins de ligne Windows, un blanc après le premier numéro ; la seconde
/// réplique, sur deux lignes, porte une faute.
const SRT: &str = concat!(
    "\u{feff}1 \r\n00:00:01,000 --> 00:00:03,000\r\nBienvenue.\r\n\r\n",
    "2\r\n00:00:03,500 --> 00:00:06,000\r\nTrois plans,\r\ndeux fondsu.\r\n\r\n",
    "3\r\n00:00:06,500 --> 00:00:09,000\r\nAu revoir.\r\n"
);

/// Ce qu'une épreuve attend la réponse d'un appel de la fenêtre : ce que
/// le client accorde à une image. Une écriture part après l'image en vol,
/// que le serveur rend en plusieurs secondes sur un poste chargé.
const RENDER: Duration = Duration::from_secs(60);

/// [`SRT`] attaché sous `fr`, à côté du rendu, par `agent`.
fn attach(agent: &mut Session) -> Outcome<Value> {
    agent.done("subtitles_set", &sidecar(SRT))
}

/// [`SRT`] attaché sous `fr` au projet fermé de `site`, ouvert, écrit puis
/// refermé par un serveur à lui : la piste entre dans le fichier.
pub fn attach_closed(site: &Site) -> Outcome<()> {
    let mut author = Author::start(site, "sous-titres.log")?;
    let path = site.project();
    let path = path.to_str().ok_or("chemin hors UTF-8")?;
    author.call("project_open", &json!({ "path": path }))?;
    author.call("subtitles_set", &sidecar(SRT))?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// Les mêmes sous-titres, incrustés sous `style` (SV-424), dans le projet
/// fermé ensuite.
pub fn attach_burnt(site: &Site, style: &Value) -> Outcome<()> {
    let mut author = Author::start(site, "sous-titres.log")?;
    let path = site.project();
    let path = path.to_str().ok_or("chemin hors UTF-8")?;
    author.call("project_open", &json!({ "path": path }))?;
    let burnt = json!({ "language": "fr", "mode": "burn_in", "style": style, "srt": SRT });
    author.call("subtitles_set", &burnt)?;
    author.call("project_save", &json!({}))?;
    author.call("project_close", &json!({}))?;
    author.finish()
}

/// `subtitles_set` de `srt` sous `fr`, à côté du rendu.
fn sidecar(srt: &str) -> Value {
    json!({ "language": "fr", "mode": "sidecar", "srt": srt })
}

/// Le texte que `subtitles_get` rend à l'agent sous `fr`.
fn agent_srt(agent: &mut Session) -> Outcome<String> {
    let read = agent.done("subtitles_get", &json!({ "language": "fr" }))?;
    Ok(read["srt"].as_str().ok_or("srt absent")?.to_owned())
}

/// Vrai tant qu'un appel du bureau de la fenêtre est en vol.
fn busy(shown: &Shown) -> bool {
    let Some(window) = shown.harness.state().as_ref() else {
        return false;
    };
    matches!(window.review().phase(), Phase::Attached(desk) if desk.busy())
}

/// Les images que le moniteur de la fenêtre a reçues.
fn shots(shown: &Shown) -> u64 {
    let Some(window) = shown.harness.state().as_ref() else {
        return 0;
    };
    let Phase::Attached(desk) = window.review().phase() else {
        return 0;
    };
    desk.monitor().shot().map_or(0, |(_, rank)| rank)
}

/// Les images où l'appel que la fenêtre vient de faire partir revient.
fn answered(shown: &mut Shown) -> TestResult {
    shown.until_within(RENDER, |shown| !busy(shown))
}

/// Chaque `preview` que le serveur a reçue rendue au moniteur : aucun
/// rendu ne reste en vol quand l'épreuve tue le serveur, dont le ffmpeg
/// survivrait à son parent.
fn rendered(shared: &Shared, shown: &mut Shown) -> TestResult {
    shown.until_within(RENDER, |shown| {
        let asked = shared.received(&["preview"]);
        asked
            .first()
            .is_some_and(|asked| *asked as u64 == shots(shown))
    })
}

/// `fr` tapée dans le champ de la rangée des sous-titres, Entrée, puis la
/// réplique `cue` choisie d'un clic, que l'inspecteur montre.
pub fn read_and_choose(shown: &mut Shown, cue: &str) -> TestResult {
    let field = (Role::TextInput, "Sous-titres");
    shown
        .harness
        .get_by_role_and_label(field.0, field.1)
        .click();
    shown.harness.step();
    let typed = shown.harness.get_by_role_and_label(field.0, field.1);
    typed.type_text("fr");
    shown.harness.step();
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    shown.until_within(RENDER, |shown| shown.shows(cue))?;
    shown.harness.get_by_label(cue).click();
    shown.harness.step();
    shown.until_shown("Numéro").map(drop)
}

/// Tout le champ `label` de l'inspecteur remplacé par `text`, Entrée, puis
/// la réponse de l'écriture.
fn retype(shown: &mut Shown, label: &str, text: &str) -> TestResult {
    shown.harness.get_by_label(label).click();
    shown.harness.step();
    shown
        .harness
        .key_press_modifiers(Modifiers::COMMAND, Key::A);
    shown.harness.step();
    shown.harness.get_by_label(label).type_text(text);
    shown.harness.step();
    shown.harness.key_press(Key::Enter);
    shown.harness.step();
    answered(shown)
}

/// Le serveur partagé du projet de test, ouvert par l'agent, qui y attache
/// [`SRT`] ; la fenêtre jointe sur un écran large, qui le montre.
fn joined(site: &Site, runtime: &Bounded) -> Outcome<(Shared, Session, Shown)> {
    let shared = Shared::start(site, &[])?;
    let mut agent = shared.agent()?;
    open(&mut agent, site)?;
    attach(&mut agent)?;
    let mut shown = shared.wide_window(runtime, site.project())?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    Ok((shared, agent, shown))
}

/// LE CRITÈRE de la correction : la seconde réplique choisie, sa faute
/// corrigée dans l'inspecteur et validée ; une seconde session relit les
/// sous-titres corrigés, la marque d'ordre d'octets, les fins de ligne
/// Windows, le blanc du premier numéro et les deux autres répliques octet
/// pour octet. Le journal compte un seul `subtitles_set` de la fenêtre.
///
/// La mutation qu'elle tue, dans `crates/review/src/client/write/request.rs` :
/// le texte écrit sous le champ `text`, que le serveur refuse ; l'agent relit
/// la faute.
#[test]
fn a_cue_corrected_in_the_window_is_read_back_corrected_and_the_others_intact() -> TestResult {
    let site = Site::new("partage-sous-titres")?;
    if !montage::write(&site, "a_cue_corrected_in_the_window_is_read_back")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    read_and_choose(&mut shown, "Trois plans,\ndeux fondsu.")?;
    retype(&mut shown, "Texte", "Trois plans,\ndeux fondus.")?;
    let expected = concat!(
        "\u{feff}1 \r\n00:00:01,000 --> 00:00:03,000\r\nBienvenue.\r\n\r\n",
        "2\r\n00:00:03,500 --> 00:00:06,000\r\nTrois plans,\r\ndeux fondus.\r\n\r\n",
        "3\r\n00:00:06,500 --> 00:00:09,000\r\nAu revoir.\r\n"
    );
    assert_eq!(agent_srt(&mut agent)?, expected);
    assert!(
        shown.shows("Trois plans,\ndeux fondus."),
        "{:?}",
        shown.harness.root()
    );
    assert_eq!(shared.received(&["subtitles_set"]), [2]);
    rendered(&shared, &mut shown)
}

/// LE CRITÈRE du refus : la fin de la troisième réplique tapée avant son
/// début part telle quelle ; le serveur la refuse, la barre le dit mot pour
/// mot, tel que l'agent lit le refus du même texte, et une seconde session
/// relit les sous-titres d'avant, octet pour octet.
///
/// La mutation qu'elle tue, dans `crates/review/src/domain/subtitles/correction.rs` :
/// une fin avant le début retenue par la fenêtre, qui n'envoie rien et ne
/// dit rien.
#[test]
fn a_cue_ending_before_its_start_is_refused_by_the_server_and_writes_nothing() -> TestResult {
    let site = Site::new("partage-sous-titres-refus")?;
    if !montage::write(&site, "a_cue_ending_before_its_start_is_refused")? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let (shared, mut agent, mut shown) = joined(&site, &runtime)?;
    read_and_choose(&mut shown, "Au revoir.")?;
    let before = said(&shown.harness);
    retype(&mut shown, "Fin", "00:00:06.000")?;
    shown.harness.step();
    let after = said(&shown.harness);
    assert_eq!(agent_srt(&mut agent)?, SRT);
    let reversed = SRT.replacen("06,500 --> 00:00:09,000", "06,500 --> 00:00:06,000", 1);
    let refusal = agent.call("subtitles_set", &sidecar(&reversed))?;
    assert_eq!(refusal["isError"], json!(true), "{refusal}");
    let written = &refusal["structuredContent"];
    let code = written["code"].as_str().ok_or("code absent")?;
    let message = written["message"].as_str().ok_or("message absent")?;
    assert_eq!(told(&before, &after), [code, message]);
    assert_eq!(shared.received(&["subtitles_set"]), [3]);
    rendered(&shared, &mut shown)
}
