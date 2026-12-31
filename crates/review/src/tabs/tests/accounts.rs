//! Publier, File d'attente et Connexions de Diffusion dans le harnais, sur
//! un faux Buffer et un faux site : les comptes et les posts de chaque clé,
//! la publication, la suppression, et le réglage du site.

use std::path::{Path, PathBuf};
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui::{DroppedFile, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::Value;
use svarog_platform::secret::SecretString;

use super::{TestResult, count, harness, runtime, tabs};
use crate::buffer::tests::Fake;
use crate::buffer::{BufferError, BufferKeys};
use crate::publish::SiteConfig;
use crate::publish::tests::{Noted, PC_KEY, buffer};
use crate::tabs::{Tabs, TabsConfig};

type Shown = (Harness<'static, Tabs>, tokio::runtime::Runtime);

/// Un compte Instagram et un compte X par clé.
const WORLD: &[(&str, &str)] = &[("ig", "instagram"), ("x", "twitter")];

#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

/// Diffusion ouverte sur la vue `view` et les clés `raw` ; la clé `morte`
/// est refusée par Buffer.
fn opened(raw: &[&str], noted: &Noted, view: &str) -> Result<Shown, Box<dyn std::error::Error>> {
    let runtime = runtime()?;
    let mut keys = BufferKeys::default();
    for key in raw {
        keys.add(key)?;
    }
    let answer = buffer(WORLD, noted);
    let fake = Fake::new(move |key: &str, body: &Value| {
        if key == "morte" {
            return Err(BufferError::KeyRefused);
        }
        answer(key, body)
    });
    let mut harness = harness(tabs(TabsConfig::default(), &runtime, keys, fake));
    // Diffusion est au deuxième rang de la barre.
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    harness.run();
    harness.get_by_label(view).click();
    settle(&mut harness, |harness| {
        harness.query_by_label("Lecture en cours…").is_none()
    });
    Ok((harness, runtime))
}

/// Dessine jusqu'à ce que `done` le dise, une seconde au plus.
fn settle(harness: &mut Harness<'_, Tabs>, done: impl Fn(&Harness<'_, Tabs>) -> bool) {
    for _ in 0..100 {
        harness.run();
        if done(harness) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Coche le compte `name`, dépose `files`, écrit la légende.
fn compose(harness: &mut Harness<'_, Tabs>, name: &str, files: &[&str], caption: &str) {
    if let Some(case) = harness.query_all_by_label(name).next() {
        case.click();
    }
    for file in files {
        let dropped: Arc<dyn DroppedFile + Send + Sync> = Arc::new(Dropped(PathBuf::from(file)));
        harness.input_mut().dropped_files.push(dropped);
    }
    harness.run();
    let field = harness.get_by_role(Role::MultilineTextInput);
    field.focus();
    field.type_text(caption);
    harness.run();
}

#[test]
fn publish_lists_the_channels_of_every_key_and_says_a_refused_one() -> TestResult {
    let noted = Noted::default();
    let (harness, _runtime) = opened(&["k1", "morte"], &noted, "Publier")?;
    assert_eq!(count(&harness, "ig"), 1, "sa case");
    assert_eq!(count(&harness, "k1@buffer.test"), 2, "une ligne par compte");
    assert_eq!(count(&harness, "programmé"), 0, "les posts sont ailleurs");
    assert!(
        harness
            .query_by_label("Clé 2 : clé refusée par Buffer")
            .is_some()
    );
    Ok(())
}

#[test]
fn the_queue_lists_the_posts_of_every_key_and_says_a_refused_one() -> TestResult {
    let noted = Noted::default();
    let (harness, _runtime) = opened(&["k1", "morte"], &noted, "File d'attente")?;
    assert_eq!(count(&harness, "programmé"), 1);
    assert_eq!(count(&harness, "ig"), 1, "le compte de son post");
    assert!(harness.query_by_label("À venir · 1").is_some());
    assert!(
        harness
            .query_by_label("Clé 2 : clé refusée par Buffer")
            .is_some()
    );
    Ok(())
}

#[test]
fn a_publication_goes_to_the_checked_account_with_the_link_the_site_gave() -> TestResult {
    let noted = Noted::default();
    let (mut harness, _runtime) = opened(&["k1"], &noted, "Publier")?;
    compose(&mut harness, "ig", &["/videos/clip.mp4"], "Bonjour");
    harness.get_by_label("Publier sur 1 compte").click();
    settle(&mut harness, |harness| {
        harness.query_by_label("1 post créé.").is_some()
    });
    let created = noted.created();
    assert_eq!(created.len(), 1);
    assert_eq!(created[0].1["channelId"], "ig-k1");
    assert_eq!(created[0].1["text"], "Bonjour");
    assert_eq!(
        created[0].1["assets"][0]["video"]["url"],
        "https://site.test/clip.mp4?f=brut"
    );
    assert_eq!(created[0].1["mode"], "shareNow");
    Ok(())
}

#[test]
fn text_alone_on_instagram_is_refused_before_anything_is_sent() -> TestResult {
    let noted = Noted::default();
    let (mut harness, _runtime) = opened(&["k1"], &noted, "Publier")?;
    compose(&mut harness, "ig", &[], "Rien que du texte");
    harness.get_by_label("Texte").click();
    harness.run();
    harness.get_by_label("Publier sur 1 compte").click();
    harness.run();
    assert!(harness.query_by_label("ig : un fichier attendu").is_some());
    assert!(noted.created().is_empty());
    Ok(())
}

#[test]
fn a_scheduled_post_is_deleted_with_the_key_that_holds_it() -> TestResult {
    let noted = Noted::default();
    let (mut harness, _runtime) = opened(&["k1"], &noted, "File d'attente")?;
    harness.get_by_label("Supprimer").click();
    settle(&mut harness, |harness| {
        harness.query_by_label("Post supprimé.").is_some()
    });
    assert_eq!(noted.deleted(), ["p-k1"]);
    Ok(())
}

/// Colle `key` dans le champ de la clé du PC, et enregistre.
fn save_pc_key(harness: &mut Harness<'_, Tabs>, key: &str) -> TestResult {
    // Deux champs masqués : la clé Buffer, puis la clé du PC.
    let field = harness
        .query_all_by_role(Role::PasswordInput)
        .last()
        .ok_or("champ absent")?;
    field.focus();
    field.type_text(key);
    harness.run();
    harness.get_by_label("Enregistrer le site").click();
    harness.run();
    Ok(())
}

#[test]
fn the_pc_key_pasted_in_connections_is_kept_never_shown_and_given_to_write() -> TestResult {
    let noted = Noted::default();
    let (mut harness, _runtime) = opened(&[], &noted, "Connexions")?;
    save_pc_key(&mut harness, PC_KEY)?;
    assert!(harness.query_by_label_contains(PC_KEY).is_none());
    assert!(harness.query_by_label("Clé du PC gardée").is_some());
    let written = harness
        .state_mut()
        .take_site()
        .map(SiteConfig::write)
        .transpose()?;
    let read = SiteConfig::read(&written.unwrap_or_default());
    assert_eq!(read.key().map(SecretString::expose_secret), Some(PC_KEY));
    save_pc_key(&mut harness, "svm_court")?;
    let refused = "la clé du PC s'écrit svm_ puis 64 chiffres hexadécimaux";
    assert!(harness.query_by_label(refused).is_some());
    assert!(harness.state_mut().take_site().is_none());
    Ok(())
}

/// Un export que le montage demande à publier ouvre Diffusion sur Publier,
/// le fichier déjà dans la publication (SV-367), une seule fois même
/// redemandé.
#[test]
fn an_export_to_publish_opens_broadcast_on_publish_with_the_file_in_the_post() -> TestResult {
    let runtime = runtime()?;
    let mut keys = BufferKeys::default();
    keys.add("cle")?;
    let fake = Fake::new(buffer(WORLD, &Noted::default()));
    let tabs = tabs(TabsConfig::default(), &runtime, keys, fake);
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |_| {
            Some(crate::Handoff::File(PathBuf::from("/exports/final.mp4")))
        });
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1_200.0, 760.0))
        .build_ui_state(show, tabs);
    settle(&mut harness, |harness| {
        harness.query_by_label("/exports/final.mp4").is_some()
    });
    assert_eq!(harness.state().current(), crate::tabs::Tab::Broadcast);
    assert_eq!(harness.query_all_by_label("/exports/final.mp4").count(), 1);
    Ok(())
}

/// LE CRITÈRE (SV-473) : un texte que l'onglet Générer passe en légende
/// ouvre Diffusion sur Publier, la légende dans son champ.
#[test]
fn a_caption_from_generate_opens_publish_with_it_in_the_caption_field() -> TestResult {
    let runtime = runtime()?;
    let mut keys = BufferKeys::default();
    keys.add("cle")?;
    let fake = Fake::new(buffer(WORLD, &Noted::default()));
    let tabs = tabs(TabsConfig::default(), &runtime, keys, fake);
    let caption = "Ton levain rate ? Voilà pourquoi.";
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |_| Some(crate::Handoff::Caption(caption.into())));
    };
    let mut harness = Harness::builder()
        .with_size(egui::vec2(1_200.0, 760.0))
        .build_ui_state(show, tabs);
    // Le champ attendu, pas seulement l'onglet : Publier se montre une fois
    // les comptes lus au faux Buffer, que « Lecture en cours… » précède.
    // Deux images ne suffisaient pas à un runner lent (SV-509).
    let field = egui::accesskit::Role::MultilineTextInput;
    settle(&mut harness, |harness| {
        harness.query_by_role(field).is_some()
    });
    assert_eq!(harness.state().current(), crate::tabs::Tab::Broadcast);
    let field = harness.get_by_role(field);
    assert_eq!(field.accesskit_node().value().as_deref(), Some(caption));
    Ok(())
}
