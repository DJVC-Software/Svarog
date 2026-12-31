//! Un post publié depuis Svarog relié à son projet (SV-435) : l'identifiant
//! que Buffer rend, le fichier publié, et la vidéo lue dans le `.svarog`
//! à côté, gardés dans le fichier de Diffusion.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use std::thread;
use std::time::Duration;

use egui::accesskit::Role;
use egui::{DroppedFile, Key, Modifiers};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::Value;

use super::memo::Jar;
use super::{NOW, Nobody, TestResult, harness, pages, runtime};
use crate::buffer::tests::Fake;
use crate::buffer::{BufferKeys, Relay};
use crate::publish::tests::{Noted, buffer};
use crate::tabs::{Tabs, TabsConfig};

const PROJECT: &str = r#"{"timeline":{"settings":{"resolution":[1080,1920]},"tracks":[
  {"kind":"Video","clips":[{"position":"0/1","source":{"duration":"21/1"}}]}]}}"#;

#[derive(Debug)]
struct Dropped(PathBuf);

impl DroppedFile for Dropped {
    fn path(&self) -> &std::path::Path {
        &self.0
    }

    fn bytes(&self) -> Result<Vec<u8>, String> {
        Err("jamais lu".to_owned())
    }
}

/// Dessine jusqu'à ce que `done` le dise, deux secondes au plus.
fn until(harness: &mut Harness<'_, Tabs>, done: impl Fn(&Harness<'_, Tabs>) -> bool) {
    for _ in 0..200 {
        harness.run();
        if done(harness) {
            return;
        }
        thread::sleep(Duration::from_millis(10));
    }
}

/// Coche `ig`, dépose `file`, écrit une légende et publie.
fn publish(harness: &mut Harness<'_, Tabs>, file: PathBuf) {
    harness.get_by_label("ig").click();
    let dropped: Arc<dyn DroppedFile + Send + Sync> = Arc::new(Dropped(file));
    harness.input_mut().dropped_files.push(dropped);
    harness.run();
    let field = harness.get_by_role(Role::MultilineTextInput);
    field.focus();
    field.type_text("Épisode 1");
    harness.run();
    harness.get_by_label("Publier sur 1 compte").click();
}

#[test]
fn a_video_published_from_here_is_kept_with_its_project() -> TestResult {
    let dir = std::env::temp_dir().join(format!("svarog-lien-{}", std::process::id()));
    fs::create_dir_all(&dir)?;
    fs::write(dir.join("episode.svarog"), PROJECT)?;
    let runtime = runtime()?;
    let fake = Fake::new(buffer(&[("ig", "instagram")], &Noted::default()));
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(fake),
        Arc::new(Nobody),
        || NOW,
    );
    let mut keys = BufferKeys::default();
    keys.add("k1")?;
    let jar = Jar::default();
    let mut harness = harness(Tabs::new(
        TabsConfig::default(),
        pages(relay, keys, Box::new(jar.clone())),
    ));
    harness.key_press_modifiers(Modifiers::COMMAND, Key::Num2);
    harness.run();
    harness.get_by_label("Publier").click();
    until(&mut harness, |harness| {
        harness.query_by_label("ig").is_some()
    });
    publish(&mut harness, dir.join("final.mp4"));
    until(&mut harness, |_| {
        jar.bytes().windows(7).any(|bytes| bytes == b"nouveau")
    });
    let file: Value = serde_json::from_slice(&jar.bytes())?;
    let link = &file["archive"]["links"][0];
    assert_eq!(link["post"], "nouveau");
    assert_eq!(link["video"]["frame"], "vertical");
    assert_eq!(link["video"]["seconds"], 21.0);
    fs::remove_dir_all(&dir)?;
    Ok(())
}
