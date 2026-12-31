//! Les images de l'écriture dans l'onglet Générer (SV-473) : un texte
//! demandé à un Anthropic simulé pour la chaîne « Negronis », ses deux
//! exemples et l'accroche d'où il part, revenu en carte, « Ce qui part »
//! déplié ; puis un style de titre revenu en préréglage. Le service est
//! un serveur HTTP local, le trousseau un trousseau en mémoire : aucune
//! clé réelle, aucun appel payant. Ce que `just capture` écrit dans
//! `target/captures/ecrire.png` et `ecrire-style.png`.

use std::cell::RefCell;
use std::error::Error as StdError;
use std::path::Path;
use std::rc::Rc;
use std::sync::Arc;
use std::time::{Duration, Instant};

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::{NodeT, Queryable};
use serde_json::json;
use svarog_platform::secret::SecretString;
use svarog_review::{Book, Endpoints, Kept, Keyring, ProjectPath, Providers, Setup, SystemFont};
use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::TcpListener;
use tokio::runtime::Runtime;

use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

const SCREEN: [f32; 2] = [1600.0, 1000.0];
const PICTURE: &str = "../../target/captures/ecrire.png";
const STYLE: &str = "../../target/captures/ecrire-style.png";

/// Anthropic branché et son premier envoi déjà confirmé.
const BOOK: &str = r#"{"plugged": ["anthropic"], "consents": ["anthropic"]}"#;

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

/// Ce que le service simulé rend à `request` : la liste des modèles, un
/// style à une demande de sortie stricte, une accroche sinon.
fn answer(request: &str) -> String {
    if request.starts_with("GET /v1/models") {
        return json!({ "data": [{ "id": "claude-capture" }] }).to_string();
    }
    let text = if request.contains("output_config") {
        json!({
            "name": "Néon pop", "font_family": null, "size_px": 96, "color": "#ffffffff",
            "bold": true, "outline": { "color": "#00e5ffff", "width_px": 6 },
            "shadow": { "color": "#ff00ffcc", "offset_x_px": 0, "offset_y_px": 0, "blur_px": 18 },
            "background": null, "entrance": { "kind": "pop", "duration_ms": 120 },
            "exit": { "kind": "fade", "duration_ms": 300 }
        })
        .to_string()
    } else {
        "Tu rates ton levain ? Le problème, c'est ton bocal.".to_owned()
    };
    json!({ "content": [{ "type": "text", "text": text }] }).to_string()
}

/// Un service local qui répond comme Anthropic.
fn service(runtime: &Runtime) -> Result<String, Box<dyn StdError>> {
    let listener = runtime.block_on(TcpListener::bind("127.0.0.1:0"))?;
    let base = format!("http://{}", listener.local_addr()?);
    runtime.spawn(async move {
        while let Ok((mut stream, _)) = listener.accept().await {
            let mut request = vec![0_u8; 65536];
            // Une requête de capture tient en une lecture ; le reste est ignoré.
            let read = stream.read(&mut request).await.unwrap_or_default();
            let body = answer(&String::from_utf8_lossy(&request[..read]));
            let head = format!(
                "HTTP/1.1 200 OK\r\ncontent-type: application/json\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                body.len()
            );
            let _ = stream.write_all(head.as_bytes()).await;
            let _ = stream.write_all(body.as_bytes()).await;
        }
    });
    Ok(base)
}

/// Deux exemples de la chaîne « Negronis », comme l'écriture les garde.
fn examples(dir: &Path) -> Result<(), Box<dyn StdError>> {
    let channel = dir.join("negronis");
    std::fs::create_dir_all(&channel)?;
    std::fs::write(channel.join("chaine.json"), r#"{"name": "Negronis"}"#)?;
    std::fs::write(
        channel.join("episode-3.md"),
        "On a tout raté. Le four, la pâte, le timing. Et c'est là que ça devient drôle.",
    )?;
    std::fs::write(
        channel.join("legende-croissant.txt"),
        "Trois heures de feuilletage pour un croissant en forme de chaussette. Ça valait le coup ?",
    )?;
    Ok(())
}

/// La fenêtre sur le projet de test, l'onglet Générer ouvert sur Texte ;
/// `None` sans les médias du projet de test.
fn writing(
    site: &Site,
    runtime: &Bounded,
    providers: &Runtime,
) -> Result<Option<(Shown, Painter)>, Box<dyn StdError>> {
    if !montage::write(site, "capture-ecrire")? {
        return Ok(None);
    }
    let setup = Setup {
        endpoints: Endpoints {
            anthropic: service(providers)?,
            ..Endpoints::default()
        },
        work: site.dir.join("fournisseurs"),
        local: None,
    };
    let book = (Book::read(BOOK.as_bytes()), setup);
    let wired = Providers::new(
        providers.handle().clone(),
        Arc::new(Memory),
        Arc::new(Nobody),
        book,
    );
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(site, site.server(), runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    let writing = site.dir.join("ecriture");
    examples(&writing)?;
    let project = ProjectPath::new(site.project())?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.forge(Rc::new(RefCell::new(wired)), &project, &writing);
    shown.until_shown("Médias")?;
    for button in ["Générer", "Texte"] {
        click(&mut shown, button);
    }
    Ok(Some((shown, painter)))
}

fn click(shown: &mut Shown, label: &str) {
    shown
        .harness
        .get_by_role_and_label(Role::Button, label)
        .click();
    shown.harness.run_steps(2);
}

/// Le menu déroulant de rang `rank` ouvert, puis `pick` choisi.
fn choose(shown: &mut Shown, rank: usize, pick: &str) {
    if let Some(combo) = shown.harness.query_all_by_role(Role::ComboBox).nth(rank) {
        combo.click();
    }
    shown.harness.run_steps(2);
    if let Some(choice) = shown.harness.query_all_by_label(pick).last() {
        choice.click();
    }
    shown.harness.run_steps(2);
}

/// `text` tapé dans le champ de la demande, le dernier champ de plusieurs
/// lignes.
fn typed(shown: &mut Shown, text: &str) {
    let field = || {
        shown
            .harness
            .query_all_by_role(Role::MultilineTextInput)
            .last()
    };
    if let Some(field) = field() {
        field.focus();
    }
    shown.harness.step();
    // Ce qui restait dans le champ part avant la frappe.
    shown
        .harness
        .key_press_modifiers(egui::Modifiers::COMMAND, egui::Key::A);
    shown.harness.step();
    if let Some(field) = shown
        .harness
        .query_all_by_role(Role::MultilineTextInput)
        .last()
    {
        field.type_text(text);
    }
    shown.harness.step();
}

/// Une image toutes les vingt millisecondes jusqu'à `label`.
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

/// « Ce qui part » défilé jusqu'à la demande : c'est elle qui part.
fn unrolled(shown: &mut Shown) {
    if let Some(header) = shown.harness.query_by_label("Ce qui part") {
        header.hover();
    }
    shown.harness.event(egui::Event::MouseWheel {
        unit: egui::MouseWheelUnit::Point,
        delta: vec2(0.0, -240.0),
        phase: egui::TouchPhase::Move,
        modifiers: egui::Modifiers::NONE,
    });
    shown.harness.run_steps(8);
}

/// Le calque « Titre » de la timeline choisi, pas le bouton de la barre.
fn pick_title(shown: &mut Shown) {
    let layer = shown
        .harness
        .query_all_by_label("Titre")
        .find(|node| node.accesskit_node().role() != Role::Button);
    if let Some(layer) = layer {
        layer.click();
    }
    shown.harness.run_steps(2);
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_writing_in_the_generate_tab_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-ecrire")?;
    let (runtime, providers) = (Bounded::new()?, Runtime::new()?);
    let Some((mut shown, painter)) = writing(&site, &runtime, &providers)? else {
        return Ok(());
    };
    choose(&mut shown, 1, "Negronis");
    choose(&mut shown, 2, "Contre-intuition");
    typed(
        &mut shown,
        "Une accroche pour la vidéo du pain au levain raté",
    );
    click(&mut shown, "Envoyer");
    arrived(&mut shown, "Poser comme titre")?;
    typed(&mut shown, "Une légende courte pour la même vidéo");
    click(&mut shown, "Ce qui part");
    unrolled(&mut shown);
    let manifest = Path::new(env!("CARGO_MANIFEST_DIR"));
    painter
        .paint(&shown.harness)
        .save(&manifest.join(PICTURE))?;
    pick_title(&mut shown);
    click(&mut shown, "Style de texte");
    typed(&mut shown, "Un titre néon qui entre en pop");
    click(&mut shown, "Envoyer");
    arrived(&mut shown, "Garder dans Textes")?;
    shown.harness.run_steps(4);
    painter.paint(&shown.harness).save(&manifest.join(STYLE))
}
