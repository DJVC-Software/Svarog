//! L'image de chaque vue de Diffusion (SV-409), de Réglages (SV-369) et du
//! Convertisseur (SV-371), sur un faux Buffer et un faux site : ce que
//! `just capture` écrit dans `target/captures/`, pour voir les pages sans
//! clé ni réseau.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use svarog_review::{
    Accounts, Analytics, BufferError, BufferKeys, Catalog, Converter, Graphql, Links, Pages, Relay,
    Reply, Reveal, Runner, SiteConfig, SystemFont, Tabs, TabsConfig, Trust, Uploader, Uploading,
};

use super::Bounded;
use super::paint::Painter;

/// La fenêtre capturée, en points.
const SCREEN: [f32; 2] = [1600.0, 900.0];
/// Chaque vue de Diffusion, et où `just capture` dépose son image.
const VIEWS: [(&str, &str); 4] = [
    (
        "Vue d'ensemble",
        "../../target/captures/diffusion-ensemble.png",
    ),
    ("Publier", "../../target/captures/diffusion-publier.png"),
    (
        "File d'attente",
        "../../target/captures/diffusion-attente.png",
    ),
    (
        "Connexions",
        "../../target/captures/diffusion-connexions.png",
    ),
];
/// Où `just capture` dépose l'image de Réglages.
const SETTINGS: &str = "../../target/captures/reglages.png";
/// Où `just capture` dépose l'image du Convertisseur.
const CONVERTER_PAGE: &str = "../../target/captures/convertisseur.png";

/// Un gestionnaire de fichiers qui ne montre rien.
#[derive(Debug)]
struct Nowhere;

impl Reveal for Nowhere {
    fn reveal(&self, _folder: &Path) -> std::io::Result<()> {
        Ok(())
    }
}
const DAY: i64 = 86_400;

/// Six comptes sur trois réseaux, et leurs posts des deux derniers mois.
pub(super) struct Showcase;

/// Les comptes : identifiant, nom, réseau, déconnecté.
const ACCOUNTS: [(&str, &str, &str, bool); 6] = [
    ("tt1", "djvc.officiel", "tiktok", false),
    ("tt2", "djvc.coulisses", "tiktok", false),
    ("ig1", "djvc", "instagram", false),
    ("ig2", "djvc.studio", "instagram", false),
    ("x1", "DJVC", "twitter", false),
    ("yt1", "DJVC Corporation", "youtube", true),
];

pub(super) fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or_default()
}

/// Les posts : un tous les trois jours par compte actif, de plus en plus
/// vus pour les premiers.
fn edges() -> Vec<Value> {
    let now = now();
    let mut edges = Vec::new();
    for day in (1..60).step_by(3) {
        for (rank, (id, _, _, gone)) in ACCOUNTS.iter().enumerate() {
            if *gone || (rank == 3 && day < 30) {
                continue;
            }
            let weight = f64::from(u8::try_from(6 - rank).unwrap_or(1));
            let views = weight * 900.0 + f64::from(60 - day) * weight * 40.0;
            let sent = rfc3339(now - i64::from(day) * DAY);
            edges.push(
                json!({ "node": { "channelId": id, "sentAt": sent, "metrics": [
                { "type": "views", "value": views, "unit": "count" },
                { "type": "likes", "value": views * 0.07, "unit": "count" },
                { "type": "comments", "value": views * 0.006, "unit": "count" },
                { "type": "shares", "value": views * 0.004, "unit": "count" },
            ] } }),
            );
        }
    }
    edges
}

/// `at` en RFC 3339, à la seconde, en UTC.
fn rfc3339(at: i64) -> String {
    let days = at.div_euclid(DAY);
    let seconds = at.rem_euclid(DAY);
    // Jours depuis l'époque vers une date civile (Howard Hinnant).
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z.rem_euclid(146_097);
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (hour, minute, second) = (seconds / 3_600, seconds % 3_600 / 60, seconds % 60);
    format!("{year:04}-{month:02}-{day:02}T{hour:02}:{minute:02}:{second:02}Z")
}

/// Les posts que Comptes suit : programmés, envoyés, un échec.
fn queue() -> Value {
    let now = now();
    let posts = [
        (
            "p1",
            "scheduled",
            "tt1",
            2 * DAY,
            "Les coulisses du clip, demain soir",
        ),
        (
            "p2",
            "scheduled",
            "ig1",
            DAY,
            "Nouveau reel : la scène finale",
        ),
        ("p3", "error", "x1", -DAY, "Teaser du prochain épisode"),
        ("p4", "sent", "tt2", -2 * DAY, "Making-of en accéléré"),
    ];
    let edges: Vec<Value> = posts
        .iter()
        .map(|(id, status, channel, shift, text)| {
            let error = (*status == "error").then(|| json!({ "message": "vidéo trop longue" }));
            json!({ "node": { "id": id, "status": status, "channelId": channel,
                "dueAt": rfc3339(now + shift), "text": text, "error": error } })
        })
        .collect();
    json!({ "posts": { "edges": edges } })
}

/// Le faux site : le lien d'un fichier est son nom.
struct Site;

impl Uploader for Site {
    fn upload<'a>(&'a self, _site: &'a SiteConfig, path: &'a Path) -> Uploading<'a> {
        let link = format!("https://site.test/{}", path.display());
        Box::pin(async move {
            Ok(Links {
                raw: link.clone(),
                feed: link.clone(),
                jpeg: link,
            })
        })
    }
}

impl Graphql for Showcase {
    fn post<'a>(&'a self, _key: &'a SecretString, body: Vec<u8>) -> Reply<'a> {
        Box::pin(async move {
            let body: Value = serde_json::from_slice(&body)
                .map_err(|error| BufferError::Unreadable(error.to_string()))?;
            let query = body["query"].as_str().unwrap_or_default();
            let data = if query.contains("query Queue") {
                queue()
            } else if query.contains("channels(") {
                let channels: Vec<Value> = ACCOUNTS
                    .iter()
                    .map(|(id, name, network, gone)| {
                        json!({ "id": id, "name": name, "service": network, "isDisconnected": gone })
                    })
                    .collect();
                json!({ "channels": channels })
            } else if query.contains("posts(") {
                json!({ "posts": { "edges": edges(), "pageInfo": { "hasNextPage": false } } })
            } else {
                json!({ "account": { "email": "studio@djvc.fr", "organizations": [{ "id": "org" }] } })
            };
            Ok(json!({ "data": data }).to_string().into_bytes())
        })
    }
}

/// Un cache de Diffusion qui ne garde rien (SV-416) : l'image montre ce
/// que le faux Buffer rend, pas ce qu'une capture d'avant aurait laissé.
#[derive(Debug)]
pub(super) struct Forgets;

impl svarog_review::Stash for Forgets {
    fn read(&self) -> Vec<u8> {
        Vec::new()
    }

    fn write(&self, _bytes: &[u8]) -> std::io::Result<()> {
        Ok(())
    }
}

/// Personne ne réveille la fenêtre : le harnais dessine quand on le lui dit.
pub(super) struct Nobody;

impl svarog_review::Wake for Nobody {
    fn wake(&self) {}
}

/// Les onglets sur le faux Buffer, une clé collée, et le peintre.
fn shown(runtime: &Bounded) -> Result<(Harness<'static, Tabs>, Painter), Box<dyn StdError>> {
    let tabs = Tabs::new(TabsConfig::default(), pages(runtime)?);
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label("écran de montage"));
            None
        });
    };
    let harness = Harness::builder()
        .with_size(vec2(SCREEN[0], SCREEN[1]))
        .renderer(painter.clone())
        .build_ui_state(show, tabs);
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    Ok((harness, painter))
}

/// Les pages des onglets sur le faux Buffer, une clé collée ; celles que
/// la capture des fenêtres détachées reprend aussi (SV-456).
pub(super) fn pages(runtime: &Bounded) -> Result<Pages, Box<dyn StdError>> {
    let handle = runtime.runtime()?.handle().clone();
    Ok(pages_on(Relay::new(
        handle,
        Arc::new(Showcase),
        Arc::new(Nobody),
        now,
    )))
}

/// Les mêmes pages, les réseaux ouverts branchés à côté de Buffer
/// (SV-497) : sans clé à eux, ils ne joignent rien.
pub(super) fn open_pages(runtime: &Bounded) -> Result<Pages, Box<dyn StdError>> {
    let handle = runtime.runtime()?.handle().clone();
    let relay = Relay::new(handle, Arc::new(Showcase), Arc::new(Nobody), now)
        .with_networks(Arc::new(svarog_review::Web::new()));
    Ok(pages_on(relay))
}

/// Les pages des onglets sur `relay`, une clé Buffer collée.
fn pages_on(relay: Relay) -> Pages {
    pages_with(
        relay,
        Catalog::new("/nonexistent/extensions".into(), Trust::default()),
    )
}

/// Les pages des onglets sur `relay`, une clé Buffer collée, et les
/// extensions de `extensions` dans Réglages (SV-498).
pub(super) fn pages_with(relay: Relay, extensions: Catalog) -> Pages {
    let keys = BufferKeys::read(br#"{"keys":["cle-de-capture"]}"#);
    Pages {
        accounts: Accounts::new(relay.clone(), Arc::new(Site), SiteConfig::default()),
        analytics: Analytics::new(keys, relay),
        // Un yt-dlp absent : la conversion lancée pour l'image échoue
        // aussitôt, et la page montre son constat.
        converter: Converter::new(
            Runner::new(
                "/nonexistent/yt-dlp".into(),
                std::env::temp_dir().join("svarog-capture-conversions"),
            ),
            Arc::new(Nowhere),
        ),
        extensions,
        stash: Box::new(Forgets),
        places: svarog_review::Places::default(),
    }
}

/// Dessine jusqu'à ce que la relève soit rentrée.
fn settle(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..200 {
        harness.step();
        let running = ["Relève en cours…", "Lecture en cours…"];
        if running
            .iter()
            .all(|label| harness.query_by_label(label).is_none())
        {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    for _ in 0..3 {
        harness.step();
    }
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_broadcast_settings_and_converter_tabs_are_written_as_pictures()
-> Result<(), Box<dyn StdError>> {
    let runtime = Bounded::new()?;
    let (mut harness, painter) = shown(&runtime)?;
    harness.step();
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    // La liste des posts nomme aussi les comptes, et Réglages les onglets
    // par leur case : le premier nommé, d'abord.
    let first = |harness: &Harness<'static, Tabs>, label: &str| {
        if let Some(node) = harness.query_all_by_label(label).next() {
            node.click();
        }
    };
    first(&harness, "Diffusion");
    settle(&mut harness);
    for (view, path) in VIEWS {
        first(&harness, view);
        settle(&mut harness);
        if view == "Publier" {
            for name in ["djvc.officiel", "djvc"] {
                first(&harness, name);
            }
            harness.step();
        }
        painter.paint(&harness).save(&root.join(path))?;
    }
    first(&harness, "Réglages");
    settle(&mut harness);
    painter.paint(&harness).save(&root.join(SETTINGS))?;
    first(&harness, "Convertisseur");
    settle(&mut harness);
    let field = harness.get_by_role(egui::accesskit::Role::TextInput);
    field.focus();
    field.type_text("https://www.tiktok.com/@djvc/video/7312345678901234567");
    harness.step();
    harness.get_by_label("Convertir").click();
    settle(&mut harness);
    painter.paint(&harness).save(&root.join(CONVERTER_PAGE))
}
