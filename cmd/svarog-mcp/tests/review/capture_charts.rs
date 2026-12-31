//! L'image des graphiques de la Vue d'ensemble (SV-425), sur un faux Buffer
//! riche : six comptes sur cinq réseaux, un post par jour ou presque
//! pendant deux mois, une semaine plus calme et un post qui a pris. Ce que
//! `just capture` écrit dans `target/captures/`, en grande fenêtre et en
//! 1280 × 720.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;
use std::thread;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use egui::accesskit::Role;
use egui::{pos2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use svarog_review::{
    Accounts, Analytics, BufferError, BufferKeys, Catalog, Converter, Graphql, Links, Pages, Relay,
    Reply, SiteConfig, SystemFont, Tabs, TabsConfig, Trust, Uploader, Uploading,
};

use super::Bounded;
use super::capture_tabs::Forgets;
use super::paint::Painter;

const DAY: i64 = 86_400;
/// Les tailles de fenêtre capturées, et le suffixe de leurs images.
const SCREENS: [([f32; 2], &str); 2] = [([1600.0, 900.0], ""), ([1280.0, 720.0], "-1280")];
/// Les comptes : identifiant, nom, réseau, vues d'un post ordinaire, un
/// post tous les combien de jours.
const ACCOUNTS: [(&str, &str, &str, f64, i64); 6] = [
    ("tt1", "djvc.officiel", "tiktok", 6_000.0, 1),
    ("tt2", "djvc.coulisses", "tiktok", 3_200.0, 2),
    ("ig1", "djvc", "instagram", 4_800.0, 1),
    ("yt1", "DJVC Corporation", "youtube", 12_500.0, 3),
    ("x1", "DJVC", "twitter", 1_400.0, 1),
    ("li1", "DJVC Software", "linkedin", 900.0, 4),
];

fn now() -> i64 {
    let since = SystemTime::now()
        .duration_since(UNIX_EPOCH)
        .unwrap_or_default();
    i64::try_from(since.as_secs()).unwrap_or_default()
}

/// `at` en RFC 3339, à la seconde, en UTC (Howard Hinnant).
fn rfc3339(at: i64) -> String {
    let (days, seconds) = (at.div_euclid(DAY), at.rem_euclid(DAY));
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

/// Les vues du post de `rank` il y a `back` jours : une houle, une
/// croissance, une semaine plus calme, et un post qui a pris.
#[allow(clippy::cast_precision_loss)]
fn views(rank: usize, base: f64, back: i64) -> f64 {
    let wave = 1.0 + 0.35 * ((back as f64) * 0.9 + rank as f64).sin();
    let growth = 1.0 + (60 - back) as f64 / 80.0;
    let calm = if (15..20).contains(&back) { 0.55 } else { 1.0 };
    let viral = if rank == 0 && back == 9 { 2.6 } else { 1.0 };
    (base * wave * growth * calm * viral).round()
}

/// Les posts des deux derniers mois, chacun avec ses compteurs.
fn edges() -> Vec<Value> {
    let now = now();
    let mut edges = Vec::new();
    for (rank, (id, _, _, base, every)) in ACCOUNTS.iter().enumerate() {
        for back in (0..60).filter(|back| back % every == 0) {
            let views = views(rank, *base, back);
            let turn = f64::from(u8::try_from(back).unwrap_or_default());
            let mix = 1.0 + 0.4 * (turn * 1.7).cos();
            let sent = rfc3339(now - back * DAY - 3_600 * (2 + back % 5));
            edges.push(
                json!({ "node": { "channelId": id, "sentAt": sent, "metrics": [
                { "type": "views", "value": views, "unit": "count" },
                { "type": "likes", "value": (views * 0.065 * mix).round(), "unit": "count" },
                { "type": "comments", "value": (views * 0.009).round(), "unit": "count" },
                { "type": "shares", "value": (views * 0.006 / mix).round(), "unit": "count" },
                { "type": "saves", "value": (views * 0.004).round(), "unit": "count" },
            ] } }),
            );
        }
    }
    edges
}

/// Le faux Buffer.
struct Rich;

impl Graphql for Rich {
    fn post<'a>(&'a self, _key: &'a SecretString, body: Vec<u8>) -> Reply<'a> {
        Box::pin(async move {
            let body: Value = serde_json::from_slice(&body)
                .map_err(|error| BufferError::Unreadable(error.to_string()))?;
            let query = body["query"].as_str().unwrap_or_default();
            let data = if query.contains("query Queue") {
                json!({ "posts": { "edges": [] } })
            } else if query.contains("channels(") {
                let channels: Vec<Value> = ACCOUNTS
                    .iter()
                    .map(|(id, name, network, _, _)| {
                        json!({ "id": id, "name": name, "service": network, "isDisconnected": false })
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

/// Un site qui ne sert pas : la Vue d'ensemble ne publie rien.
struct Site;

impl Uploader for Site {
    fn upload<'a>(&'a self, _site: &'a SiteConfig, path: &'a Path) -> Uploading<'a> {
        let link = path.display().to_string();
        Box::pin(async move {
            Ok(Links {
                raw: link.clone(),
                feed: link.clone(),
                jpeg: link,
            })
        })
    }
}

/// Personne ne réveille la fenêtre.
struct Nobody;

impl svarog_review::Wake for Nobody {
    fn wake(&self) {}
}

/// Diffusion ouverte sur le faux Buffer, en `size`, et son peintre.
fn shown(
    runtime: &Bounded,
    size: [f32; 2],
) -> Result<(Harness<'static, Tabs>, Painter), Box<dyn StdError>> {
    let handle = runtime.runtime()?.handle().clone();
    let relay = Relay::new(handle, Arc::new(Rich), Arc::new(Nobody), now);
    let keys = BufferKeys::read(br#"{"keys":["cle-de-capture"]}"#);
    let pages = Pages {
        accounts: Accounts::new(relay.clone(), Arc::new(Site), SiteConfig::default()),
        analytics: Analytics::new(keys, relay),
        converter: Converter::default(),
        extensions: Catalog::new("/nonexistent/extensions".into(), Trust::default()),
        stash: Box::new(Forgets),
        places: svarog_review::Places::default(),
    };
    let painter = Painter::default();
    let show = |ui: &mut egui::Ui, tabs: &mut Tabs| {
        tabs.show(ui, |ui| {
            egui::CentralPanel::default().show(ui, |ui| ui.label("écran de montage"));
            None
        });
    };
    let mut harness = Harness::builder()
        .with_size(vec2(size[0], size[1]))
        .renderer(painter.clone())
        .build_ui_state(show, Tabs::new(TabsConfig::default(), pages));
    svarog_review::apply(&harness.ctx, SystemFont::detect()?);
    harness.step();
    harness.get_by_label("Diffusion").click();
    settle(&mut harness);
    Ok((harness, painter))
}

/// Dessine jusqu'à ce que la relève soit rentrée.
fn settle(harness: &mut Harness<'_, Tabs>) {
    for _ in 0..200 {
        harness.step();
        if harness.query_by_label("Relève en cours…").is_none() {
            break;
        }
        thread::sleep(Duration::from_millis(10));
    }
    for _ in 0..3 {
        harness.step();
    }
}

/// Fait venir `label` dans la vue, puis dessine.
fn reach(harness: &mut Harness<'_, Tabs>, label: &str) {
    harness.get_by_label(label).scroll_to_me();
    for _ in 0..3 {
        harness.step();
    }
}

/// L'image de `harness` dans `target/captures/<name><suffix>.png`.
fn save(
    painter: &Painter,
    harness: &Harness<'_, Tabs>,
    name: &str,
    suffix: &str,
) -> Result<(), Box<dyn StdError>> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let path = root.join(format!("../../target/captures/{name}{suffix}.png"));
    painter.paint(harness).save(&path)
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_overview_charts_are_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    for (size, suffix) in SCREENS {
        let runtime = Bounded::new()?;
        let (mut harness, painter) = shown(&runtime, size)?;
        reach(&mut harness, "Courbe : Vues par jour");
        save(&painter, &harness, "diffusion-graphiques", suffix)?;
        reach(&mut harness, "Meilleurs posts");
        save(&painter, &harness, "diffusion-graphiques-bas", suffix)?;
        // Le bouton remonte dans la vue avant d'être cliqué : hors d'elle,
        // le clic tomberait à côté.
        harness
            .get_by_role_and_label(Role::Button, "Par compte")
            .scroll_to_me();
        for _ in 0..3 {
            harness.step();
        }
        harness
            .get_by_role_and_label(Role::Button, "Par compte")
            .click();
        settle(&mut harness);
        reach(&mut harness, "Courbe : Vues par jour");
        let curve = harness.get_by_label("Courbe : Vues par jour").rect();
        harness.hover_at(pos2(curve.right() - curve.width() * 0.3, curve.center().y));
        // La bulle se mesure à sa première image, et se montre à la suivante.
        for _ in 0..3 {
            harness.step();
        }
        save(&painter, &harness, "diffusion-graphiques-comptes", suffix)?;
    }
    Ok(())
}
