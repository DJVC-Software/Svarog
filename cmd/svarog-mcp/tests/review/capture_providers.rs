//! Les images de la section Fournisseurs de Réglages (SV-471) : une carte
//! branchée et essayée, une clé refusée, un service hors ligne, la voix
//! locale non installée, un serveur MCP et ses outils retenus ; et la
//! fenêtre qui confirme un premier envoi. Les services sont simulés par
//! des serveurs HTTP locaux, le trousseau par un trousseau en mémoire, le
//! serveur MCP par un petit script Python sur stdio : aucune clé réelle,
//! aucun appel payant.

use std::collections::BTreeMap;
use std::error::Error as StdError;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_platform::secret::SecretString;
use svarog_review::{
    Accounts, Analytics, Book, BufferKeys, Catalog, Converter, Endpoints, Kept, Keyring, Pages,
    Providers, Relay, Runner, Setup, SiteConfig, SystemFont, Tabs, TabsConfig, Trust,
};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

use super::Site;
use super::paint::Painter;

const SCREEN: [f32; 2] = [1200.0, 2000.0];
const SETTINGS: &str = "../../target/captures/fournisseurs-reglages.png";
const CONSENT: &str = "../../target/captures/fournisseurs-confirmation.png";

/// Un serveur MCP minimal sur stdio : la poignée de main, deux outils, et
/// rien d'autre.
const MCP: &str = r#"import json, sys
for line in sys.stdin:
    message = json.loads(line)
    if "id" not in message:
        continue
    if message["method"] == "initialize":
        result = {"protocolVersion": message["params"]["protocolVersion"],
                  "capabilities": {"tools": {}}, "serverInfo": {"name": "sons", "version": "0"}}
    elif message["method"] == "tools/list":
        result = {"tools": [
            {"name": "sound_effect", "description": "Generate a sound effect", "inputSchema": {"type": "object"}},
            {"name": "make_image", "title": "Vignette", "description": "Draw an image", "inputSchema": {"type": "object"}},
            {"name": "ping", "description": "Answers pong", "inputSchema": {"type": "object"}}]}
    else:
        result = {}
    print(json.dumps({"jsonrpc": "2.0", "id": message["id"], "result": result}), flush=True)
"#;

/// Le livre : trois services branchés, un serveur MCP, et des envois déjà
/// confirmés vers tous sauf Anthropic.
const BOOK: &str = r#"{"plugged": ["anthropic", "openai", "elevenlabs", "mcp:sons"],
    "servers": [{"name": "sons", "reach": {"command": ["python3", "SCRIPT"]}}],
    "consents": ["openai", "elevenlabs", "mcp:sons"]}"#;

/// Un trousseau en mémoire, une clé de capture par service.
#[derive(Default)]
struct Memory(Mutex<BTreeMap<String, String>>);

impl Keyring for Memory {
    fn absent(&self) -> Option<String> {
        None
    }

    fn keep<'a>(&'a self, account: &'a str, secret: SecretString) -> Kept<'a, ()> {
        let mut kept = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        kept.insert(account.into(), secret.expose_secret().into());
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

#[derive(Debug)]
struct Nowhere;

impl svarog_review::Reveal for Nowhere {
    fn reveal(&self, _folder: &Path) -> std::io::Result<()> {
        Ok(())
    }
}

/// Un service local qui rend `status` et `body` à toute requête.
fn service(
    runtime: &Runtime,
    status: u16,
    body: &'static str,
) -> Result<String, Box<dyn StdError>> {
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0"))?;
    let base = format!("http://{}", listener.local_addr()?);
    runtime.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = [0_u8; 8192];
            // Une requête courte tient en une lecture ; le reste est ignoré.
            let _ = stream.read(&mut request).await;
            let head = format!(
                "HTTP/1.1 {status} X\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{body}",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
        }
    });
    Ok(base)
}

/// Les pages des autres onglets, sans rien de branché.
fn pages(runtime: &Runtime, site: &Site) -> Pages {
    let relay = Relay::new(
        runtime.handle().clone(),
        Arc::new(svarog_review::BufferHttps::new()),
        Arc::new(Nobody),
        || 0,
    );
    Pages {
        accounts: Accounts::new(
            relay.clone(),
            Arc::new(svarog_review::SiteHttps::new()),
            SiteConfig::default(),
        ),
        analytics: Analytics::new(BufferKeys::default(), relay),
        converter: Converter::new(
            Runner::new("/nonexistent/yt-dlp".into(), std::env::temp_dir()),
            Arc::new(Nowhere),
        ),
        extensions: Catalog::new(site.dir.join("extensions"), Trust::default()),
        stash: Box::new(super::capture_tabs::Forgets),
        places: svarog_review::Places::default(),
    }
}

/// Les fournisseurs sur les services simulés : Anthropic répond, `OpenAI`
/// refuse la clé, `ElevenLabs` n'écoute pas.
fn providers(runtime: &Runtime, site: &Site) -> Result<Providers, Box<dyn StdError>> {
    let script = site.dir.join("sons.py");
    std::fs::write(&script, MCP)?;
    let book = Book::read(
        BOOK.replace("SCRIPT", &script.display().to_string())
            .as_bytes(),
    );
    let closed = std::net::TcpListener::bind("127.0.0.1:0")?.local_addr()?;
    let models = r#"{"data":[{"id":"claude-opus-5-5"},{"id":"claude-sonnet-5"}]}"#;
    let refused = r#"{"error":{"code":"invalid_api_key","message":"Incorrect API key"}}"#;
    let setup = Setup {
        endpoints: Endpoints {
            anthropic: service(runtime, 200, models)?,
            openai: service(runtime, 401, refused)?,
            elevenlabs: format!("http://{closed}"),
        },
        work: site.dir.join("fournisseurs"),
        local: None,
    };
    let keyring: Arc<dyn Keyring> = Arc::new(Memory::default());
    let handle = runtime.handle().clone();
    Ok(Providers::new(
        handle,
        keyring,
        Arc::new(Nobody),
        (book, setup),
    ))
}

/// Les onglets, leurs fournisseurs sur les services simulés.
fn tabs(runtime: &Runtime, site: &Site) -> Result<Tabs, Box<dyn StdError>> {
    let mut tabs = Tabs::new(TabsConfig::default(), pages(runtime, site));
    tabs.equip(providers(runtime, site)?);
    Ok(tabs)
}

/// Essaie `OpenAI`, `ElevenLabs` et le serveur MCP, déjà confirmés,
/// jusqu'à leur réponse.
fn try_confirmed(harness: &mut Harness<'_, Tabs>) -> Result<(), Box<dyn StdError>> {
    for index in [1, 2, 3] {
        let button = harness.get_all_by_label("Essayer").nth(index);
        button.ok_or("bouton absent")?.click();
        harness.step();
    }
    until(harness, |harness| {
        harness.query_by_label("Hors ligne").is_some()
            && harness.query_by_label("Clé refusée").is_some()
            && harness.query_by_label_contains("Vignette").is_some()
    })
}

/// Mène la fenêtre jusqu'à ce que `ready` le dise.
fn until(
    harness: &mut Harness<'_, Tabs>,
    ready: impl Fn(&Harness<'_, Tabs>) -> bool,
) -> Result<(), Box<dyn StdError>> {
    let start = Instant::now();
    while !ready(harness) {
        if start.elapsed() > Duration::from_secs(20) {
            return Err("la page n'y arrive pas".into());
        }
        std::thread::sleep(Duration::from_millis(20));
        harness.step();
    }
    Ok(())
}

fn save(
    painter: &Painter,
    harness: &Harness<'_, Tabs>,
    path: &str,
) -> Result<(), Box<dyn StdError>> {
    let path: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(path);
    painter.paint(harness).save(&path)?;
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_providers_settings_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-fournisseurs")?;
    let runtime = tokio::runtime::Builder::new_multi_thread()
        .worker_threads(2)
        .enable_all()
        .build()?;
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| tabs.show(ui, |_| None);
    let mut harness = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone())
        .build_ui_state(show, tabs(&runtime, &site)?);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    harness.step();
    harness.get_by_label("Réglages").click();
    harness.step();
    try_confirmed(&mut harness)?;
    harness
        .get_all_by_label("Essayer")
        .next()
        .ok_or("bouton absent")?
        .click();
    until(&mut harness, |harness| {
        harness.query_by_label("Envoyer").is_some()
    })?;
    for _ in 0..4 {
        harness.step();
    }
    save(&painter, &harness, CONSENT)?;
    harness.get_by_label("Envoyer").click();
    until(&mut harness, |harness| {
        harness.query_by_label_contains("2 modèles").is_some()
    })?;
    for _ in 0..4 {
        harness.step();
    }
    save(&painter, &harness, SETTINGS)
}
