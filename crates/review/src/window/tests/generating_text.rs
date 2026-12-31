//! L'écriture de l'onglet « Générer » (SV-473), contre un Anthropic
//! simulé par un service local, le trousseau en mémoire, sur le projet
//! titré de `titles.rs` : un texte revenu se pose d'un clic comme titre
//! ou en légende de Publier, un style revenu se pose sur le titre choisi.

use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::rc::Rc;
use std::sync::Arc;

use egui::accesskit::Role;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;

use super::titles::{choose, layer_edits, titling};
use super::{Shown, TestResult};
use crate::client::Wake;
use crate::domain::ProjectPath;
use crate::provider::tests::keyring::Memory;
use crate::provider::tests::web::{Answer, Seen, Web};
use crate::provider::{Book, Capability, Endpoints, Providers, Setup};

struct Asleep;

impl Wake for Asleep {
    fn wake(&self) {}
}

fn answer(seen: &Seen, text: &str) -> Answer {
    let body = if seen.path.starts_with("/v1/models") {
        json!({ "data": [{ "id": "claude-neuf" }] })
    } else {
        json!({ "content": [{ "type": "text", "text": text }] })
    };
    (200, "application/json", body.to_string().into_bytes())
}

fn hook(seen: &Seen) -> Answer {
    answer(seen, "Ton levain rate ? Voilà pourquoi.")
}

fn badge(seen: &Seen) -> Answer {
    let style = json!({
        "name": "Badge jaune", "font_family": null, "size_px": 72, "color": "#111111ff",
        "bold": true, "outline": null, "shadow": null,
        "background": { "color": "#ffd400ff", "padding_px": 24, "radius_px": 16 },
        "entrance": { "kind": "pop", "duration_ms": 120 }, "exit": null
    });
    answer(seen, &style.to_string())
}

fn fresh(name: &str) -> std::io::Result<PathBuf> {
    let dir = std::env::temp_dir().join(format!("svarog-ecrire-{name}-{}", std::process::id()));
    let _absent = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir)?;
    Ok(dir)
}

/// La fenêtre titrée, l'onglet Générer ouvert sur Texte, Anthropic
/// branché, confirmé et simulé à `base`.
fn writing(
    dir: &Path,
    runtime: &tokio::runtime::Runtime,
    base: &str,
) -> Result<Shown, Box<dyn std::error::Error>> {
    let mut shown = Shown::wide(titling)?;
    shown.until_shown("Générique")?;
    let keyring = Memory::default();
    keyring.put("anthropic", "cle-de-test-4321");
    let setup = Setup {
        endpoints: Endpoints {
            anthropic: base.into(),
            ..Endpoints::default()
        },
        work: dir.join("travail"),
        local: None,
    };
    let book = Book::read(br#"{"plugged": ["anthropic"], "consents": ["anthropic"]}"#);
    let providers = Providers::new(
        runtime.handle().clone(),
        Arc::new(keyring),
        Arc::new(Asleep),
        (book, setup),
    );
    let project = ProjectPath::new(dir.join("essai.svarog"))?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.forge(
        Rc::new(RefCell::new(providers)),
        &project,
        &dir.join("ecriture"),
    );
    shown.harness.step();
    click(&mut shown, "Générer");
    click(&mut shown, "Texte");
    Ok(shown)
}

fn click(shown: &mut Shown, label: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.step();
}

/// `prompt` tapé, en style si `style` le dit, puis Envoyer ; la carte
/// attendue jusqu'à `label`.
fn sent(shown: &mut Shown, (prompt, style): (&str, bool), label: &str) -> TestResult {
    if let Some(forge) = shown
        .harness
        .state_mut()
        .as_mut()
        .and_then(|window| window.forge.as_mut())
    {
        forge.draft.kind = Capability::Text;
        forge.draft.writing.style = style;
        forge.draft.prompt = prompt.into();
    }
    shown.harness.step();
    click(shown, "Envoyer");
    let start = std::time::Instant::now();
    while !shown.shows(label) {
        if start.elapsed() > std::time::Duration::from_secs(5) {
            return Err(format!("{label} jamais vu").into());
        }
        std::thread::sleep(std::time::Duration::from_millis(10));
        shown.harness.step();
    }
    Ok(())
}

/// LE CRITÈRE : un texte revenu se pose d'un clic comme titre à la tête
/// de lecture, et devient d'un autre la légende de Diffusion › Publier.
#[test]
fn a_written_text_lays_as_a_title_and_goes_to_publish_as_a_caption() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("texte")?);
    let web = Web::start(&runtime, hook)?;
    let mut shown = writing(&dir, &runtime, &web.base)?;
    sent(
        &mut shown,
        ("Une accroche sur le levain", false),
        "Ton levain rate ? Voilà pourquoi.",
    )?;
    click(&mut shown, "Poser comme titre");
    shown.until(|shown| !layer_edits(shown).is_empty())?;
    let created = &layer_edits(&shown)[0];
    assert_eq!(created["op"], "create");
    assert_eq!(created["content"], "Ton levain rate ? Voilà pourquoi.");
    click(&mut shown, "Légende de publication");
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    let caption = crate::Handoff::Caption("Ton levain rate ? Voilà pourquoi.".into());
    assert_eq!(window.take_published(), Some(caption));
    Ok(())
}

/// LE CRITÈRE : un style revenu se pose d'un clic sur le titre choisi, en
/// un seul `update` qui nomme tout son style.
#[test]
fn a_written_style_applies_to_the_chosen_title_in_one_update() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("style")?);
    let web = Web::start(&runtime, badge)?;
    let mut shown = writing(&dir, &runtime, &web.base)?;
    sent(&mut shown, ("Un badge jaune", true), "Badge jaune")?;
    choose(&mut shown, "Générique")?;
    click(&mut shown, "Appliquer aux titres choisis");
    shown.until(|shown| !layer_edits(shown).is_empty())?;
    let update = &layer_edits(&shown)[0];
    assert_eq!(
        (update["op"].as_str(), update["layer_id"].as_str()),
        (Some("update"), Some("11"))
    );
    assert_eq!(update["style"]["background"], "#ffd400ff");
    assert_eq!(update["style"]["outline"], "none");
    assert_eq!(update["entrance"]["kind"], "pop");
    Ok(())
}

/// Sans titre choisi, le style ne se pose pas : le bouton le dit.
#[test]
fn without_a_chosen_title_a_style_cannot_be_applied() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("sans-titre")?);
    let web = Web::start(&runtime, badge)?;
    let mut shown = writing(&dir, &runtime, &web.base)?;
    sent(&mut shown, ("Un badge jaune", true), "Badge jaune")?;
    let button = shown
        .harness
        .get_by_role_and_label(Role::Button, "Appliquer aux titres choisis");
    assert!(button.accesskit_node().is_disabled());
    Ok(())
}

/// LE CRITÈRE : une chaîne neuve reçoit un exemple collé, que « Ce qui
/// part » montre avant tout envoi.
#[test]
fn a_pasted_example_is_kept_in_a_new_channel_and_leaves_with_the_request() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("exemple")?);
    let mut shown = writing(&dir, &runtime, "http://127.0.0.1:9")?;
    if let Some(forge) = shown
        .harness
        .state_mut()
        .as_mut()
        .and_then(|window| window.forge.as_mut())
    {
        forge.writer.naming = "Negronis".into();
        forge.writer.paste = "Le levain, c'est de la patience en bocal.".into();
        forge.draft.prompt = "Une accroche".into();
    }
    shown.harness.step();
    click(&mut shown, "Créer");
    click(&mut shown, "Garder l'exemple");
    // La liste des exemples se dessine avant le bouton : l'image suivante
    // montre celui qu'il vient de garder.
    shown.harness.step();
    let kept = "le-levain-c.md · 41 car.";
    assert!(shown.shows(kept), "{:?}", shown.harness.root());
    assert!(shown.shows("Ce qui part"));
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    let forge = window.forge.as_ref().ok_or("aucun onglet")?;
    let brief = forge.brief(&forge.request()?);
    assert!(brief.ask.system.contains("patience en bocal"));
    Ok(())
}

/// LE CRITÈRE : un préréglage gardé paraît dans le panneau « Textes », et
/// s'y pose d'un clic sur le titre choisi.
#[test]
fn a_kept_preset_applies_from_the_text_panel_to_the_chosen_title() -> TestResult {
    let (runtime, dir) = (crate::provider::tests::runtime()?, fresh("garde")?);
    let web = Web::start(&runtime, badge)?;
    let mut shown = writing(&dir, &runtime, &web.base)?;
    sent(&mut shown, ("Un badge jaune", true), "Badge jaune")?;
    click(&mut shown, "Garder dans Textes");
    click(&mut shown, "Textes");
    choose(&mut shown, "Ouverture")?;
    assert!(shown.shows("Préréglages gardés"));
    click(&mut shown, "Appliquer aux titres choisis");
    shown.until(|shown| !layer_edits(shown).is_empty())?;
    assert_eq!(layer_edits(&shown)[0]["layer_id"], "12");
    assert!(dir.join("ecriture").join("prereglages.json").exists());
    Ok(())
}
