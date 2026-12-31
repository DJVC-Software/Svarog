//! Les images de l'onglet Générer (SV-472) : un bruitage demandé à un
//! `ElevenLabs` simulé, revenu en carte et rangé dans la bibliothèque, une
//! autre demande écrite et pas encore envoyée ; puis une voix, avec sa
//! voix à donner et le coût annoncé avant l'envoi. Le service est un
//! serveur HTTP local qui rend un son tiré de `sine` par ffmpeg, le
//! trousseau un trousseau en mémoire : aucune clé réelle, aucun appel
//! payant. Ce que `just capture` écrit dans `target/captures/generer.png`
//! et `generer-voix.png`.

use std::cell::RefCell;
use std::error::Error as StdError;
use std::path::Path;
use std::process::{Command, Stdio};
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_platform::secret::SecretString;
use svarog_review::{Book, Endpoints, Kept, Keyring, ProjectPath, Providers, Setup, SystemFont};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

const SCREEN: [f32; 2] = [1600.0, 900.0];
const PICTURE: &str = "../../target/captures/generer.png";
const VOICE: &str = "../../target/captures/generer-voix.png";

/// `ElevenLabs` branché et son premier envoi déjà confirmé.
const BOOK: &str = r#"{"plugged": ["elevenlabs"], "consents": ["elevenlabs"]}"#;

/// Un trousseau qui rend une clé de capture à tout compte.
struct Memory;

impl Keyring for Memory {
    fn absent(&self) -> Option<String> {
        None
    }

    fn keep<'a>(&'a self, _account: &'a str, _secret: SecretString) -> Kept<'a, ()> {
        Box::pin(async { Ok(()) })
    }

    fn read<'a>(&'a self, _account: &'a str) -> Kept<'a, Option<SecretString>> {
        Box::pin(async { Ok(Some(SecretString::new("cle-de-capture"))) })
    }

    fn forget<'a>(&'a self, _account: &'a str) -> Kept<'a, ()> {
        Box::pin(async { Ok(()) })
    }
}

struct Nobody;

impl svarog_review::Wake for Nobody {
    fn wake(&self) {}
}

/// Un son de deux secondes tiré de `sine`, en MP3 comme `ElevenLabs` en
/// rend.
fn rendered(dir: &Path) -> Result<Vec<u8>, Box<dyn StdError>> {
    let path = dir.join("whoosh.mp3");
    let status = Command::new("ffmpeg")
        .args([
            "-y",
            "-v",
            "error",
            "-f",
            "lavfi",
            "-i",
            "sine=frequency=660:duration=2",
        ])
        .arg(&path)
        .stdin(Stdio::null())
        .status()?;
    if !status.success() {
        return Err(format!("ffmpeg : {status}").into());
    }
    Ok(std::fs::read(path)?)
}

/// Un service local qui rend `body` en `audio/mpeg` à toute requête.
fn service(runtime: &Runtime, body: Vec<u8>) -> Result<String, Box<dyn StdError>> {
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0"))?;
    let base = format!("http://{}", listener.local_addr()?);
    runtime.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = [0_u8; 16384];
            // Une requête courte tient en une lecture ; le reste est ignoré.
            let _ = stream.read(&mut request).await;
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: audio/mpeg\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(&body).await;
        }
    });
    Ok(base)
}

/// La bibliothèque du site, ses catégories créées.
fn library(site: &Site) -> Result<std::path::PathBuf, Box<dyn StdError>> {
    let library = site.root.join("bibliotheque");
    for category in ["Musique", "Bruitages", "Voix", "Images"] {
        std::fs::create_dir_all(library.join(category))?;
    }
    Ok(library)
}

/// La fenêtre sur le projet de test, l'onglet Générer ouvert sur les
/// fournisseurs simulés ; `None` sans les médias du projet de test.
fn forged(
    site: &Site,
    runtime: &Bounded,
    providers: &Runtime,
) -> Result<Option<(Shown, Painter)>, Box<dyn StdError>> {
    if !montage::write(site, "capture-generer")? {
        return Ok(None);
    }
    let library = library(site)?;
    let setup = Setup {
        endpoints: Endpoints {
            elevenlabs: service(providers, rendered(&site.dir)?)?,
            ..Endpoints::default()
        },
        work: site.dir.join("fournisseurs"),
        local: None,
    };
    let wired = Providers::new(
        providers.handle().clone(),
        Arc::new(Memory),
        Arc::new(Nobody),
        (Book::read(BOOK.as_bytes()), setup),
    );
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    let project = ProjectPath::new(site.project())?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.shelve(library);
    window.forge(
        Rc::new(RefCell::new(wired)),
        &project,
        &site.dir.join("ecriture"),
    );
    shown.until_shown("Médias")?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Générer")
        .click();
    shown.harness.run_steps(2);
    Ok(Some((shown, painter)))
}

/// `text` tapé dans le champ de la demande.
fn typed(shown: &mut Shown, text: &str) {
    shown.harness.get_by_role(Role::MultilineTextInput).focus();
    shown.harness.step();
    shown
        .harness
        .get_by_role(Role::MultilineTextInput)
        .type_text(text);
    shown.harness.step();
}

/// Une image toutes les vingt millisecondes jusqu'à `label` : un envoi
/// fini ne réveille pas le harnais.
fn arrived(shown: &mut Shown, label: &str) -> Result<(), Box<dyn StdError>> {
    let start = Instant::now();
    while !shown.shows(label) {
        if start.elapsed() > Duration::from_secs(20) {
            return Err(format!("« {label} » jamais vu").into());
        }
        std::thread::sleep(Duration::from_millis(20));
        shown.harness.step();
    }
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_generate_tab_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-generer")?;
    let (runtime, providers) = (Bounded::new()?, Runtime::new()?);
    let Some((mut shown, painter)) = forged(&site, &runtime, &providers)? else {
        return Ok(());
    };
    typed(&mut shown, "Un whoosh court et doux");
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Envoyer")
        .click();
    arrived(&mut shown, "Ajouter à la bibliothèque")?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Ajouter à la bibliothèque")
        .click();
    arrived(&mut shown, "Rangé dans Bruitages/un-whoosh-court")?;
    typed(&mut shown, "Une porte qui grince lentement");
    shown.harness.run_steps(3);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter
        .paint(&shown.harness)
        .save(&manifest.join(PICTURE))?;
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Voix")
        .click();
    shown.harness.run_steps(3);
    painter.paint(&shown.harness).save(&manifest.join(VOICE))
}
