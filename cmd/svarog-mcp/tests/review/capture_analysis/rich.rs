//! Le faux Buffer riche de la capture de l'Analyse (SV-437) : six comptes
//! de quatre niches sur cinq réseaux, 90 jours de posts dont les textes
//! portent des accroches du catalogue, des heures qui comptent, un format
//! qui monte ces deux dernières semaines, un compte dont l'ordinaire
//! change il y a 20 jours, un format qui s'use, et la réponse de l'agent.

use std::path::Path;
use std::sync::OnceLock;
use std::sync::atomic::{AtomicI64, Ordering};
use std::time::{SystemTime, UNIX_EPOCH};

use serde_json::{Value, json};
use svarog_platform::secret::SecretString;
use svarog_review::{BufferError, Graphql, Links, Reply, SiteConfig, Uploader, Uploading};

const DAY: i64 = 86_400;
const HOUR: i64 = 3_600;
/// Les comptes : identifiant, nom, réseau, niche (son nom à l'écran),
/// vues d'un post ordinaire, un post tous les combien de jours.
pub(super) const ACCOUNTS: [(&str, &str, &str, &str, f64, i64); 6] = [
    ("tt1", "cuisine.rapide", "tiktok", "Cuisine", 8_000.0, 1),
    ("ig1", "chef.maison", "instagram", "Cuisine", 5_000.0, 2),
    (
        "tt2",
        "rire.au.bureau",
        "tiktok",
        "Humour / sketch",
        12_000.0,
        1,
    ),
    ("yt1", "TechEnClair", "youtube", "Tech", 15_000.0, 2),
    ("li1", "Finances Simples", "linkedin", "Finance", 1_200.0, 2),
    ("x1", "TechEnClair", "twitter", "Tech", 2_000.0, 1),
];
/// Les textes, par accroche : celle qui marche, deux ordinaires, une qui
/// marche moins, et un texte sans accroche.
pub(super) const TEXTS: [(&str, f64); 6] = [
    ("Pourquoi personne ne t'a jamais dit ça ? #astuce", 2.1),
    ("Arrête de faire cette erreur tous les jours", 1.3),
    ("POV : tu découvres enfin la bonne méthode #pov #fyp", 1.0),
    ("Le jour où j'ai tout recommencé à zéro", 0.9),
    (
        "3 erreurs que tout le monde fait #conseils #astuce #fyp #pourtoi #viral",
        0.55,
    ),
    ("Nouvelle vidéo", 0.8),
];
/// Les heures de publication, à Paris, et ce qu'elles font aux vues.
const HOURS: [(i64, f64); 4] = [(8, 0.8), (12, 1.0), (19, 1.6), (22, 0.9)];

/// L'instant du début de la capture, et les heures passées depuis : la
/// capture relève plusieurs fois, une heure plus tard à chaque fois, pour
/// que l'histoire d'un post ait une courbe.
static START: OnceLock<i64> = OnceLock::new();
static HOURS_PASSED: AtomicI64 = AtomicI64::new(0);

fn start() -> i64 {
    *START.get_or_init(|| {
        let since = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .unwrap_or_default();
        i64::try_from(since.as_secs()).unwrap_or_default()
    })
}

/// L'horloge de la capture.
pub(crate) fn now() -> i64 {
    start() + HOURS_PASSED.load(Ordering::SeqCst) * HOUR
}

/// Avance l'horloge d'une heure ; `reset` la remet au début.
pub(crate) fn tick(reset: bool) {
    if reset {
        HOURS_PASSED.store(0, Ordering::SeqCst);
    } else {
        HOURS_PASSED.fetch_add(1, Ordering::SeqCst);
    }
}

/// La montée d'un post : ses vues finales, son temps de montée en heures,
/// et la courbure de sa montée (sous 1, il ralentit ; au-dessus, il
/// décolle).
#[derive(Clone, Copy)]
struct Career {
    last: f64,
    tau: f64,
    power: f64,
}

/// Ce qu'un post a de ses vues `age` secondes après sa publication : chacun
/// à son rythme, la plupart dans les premières heures ou le premier jour.
fn grown(career: Career, age: i64) -> f64 {
    let hours = f64::from(i32::try_from(age / 60).unwrap_or(i32::MAX)) / 60.0;
    (career.last * (1.0 - (-(hours / career.tau).powf(career.power)).exp())).round()
}

/// Le post tout neuf : il décolle.
const FRESH: Career = Career {
    last: 300_000.0,
    tau: 60.0,
    power: 1.15,
};

/// La montée du post `back` jours avant du compte de rang `rank`, de
/// `views` vues finales : un temps de montée tiré entre 3 et 30 h, semé
/// par le post.
#[allow(clippy::cast_precision_loss)]
fn career(rank: i64, back: i64, views: f64) -> Career {
    let mut seed = (rank * 1_000 + back).unsigned_abs();
    for _ in 0..3 {
        seed = (seed ^ (seed >> 31)).wrapping_mul(0x9e37_79b9_7f4a_7c15);
    }
    let spread = (seed >> 11) as f64 / (1_u64 << 53) as f64;
    Career {
        last: views,
        tau: 3.0 * 10.0_f64.powf(spread),
        power: 0.8,
    }
}

/// Les vues relevées du post `id` (`compte-jours`), publié à `sent`, à
/// l'instant `at` : ce que l'histoire de Diffusion en aurait gardé.
pub(super) fn seen(id: &str, sent: i64, at: i64) -> Option<f64> {
    let (account, back) = id.rsplit_once('-')?;
    let back: i64 = back.parse().ok()?;
    if account == "tt1" && back == 0 {
        return Some(grown(FRESH, at - sent));
    }
    let rank = ACCOUNTS.iter().position(|(name, ..)| *name == account)?;
    let rank = i64::try_from(rank).ok()?;
    let (_, _, views) = views(rank, ACCOUNTS[usize::try_from(rank).ok()?].4, back);
    Some(grown(career(rank, back, views), at - sent))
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

/// Un site qui ne sert pas : l'Analyse ne publie rien.
pub(super) struct Site;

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
pub(super) struct Nobody;

impl svarog_review::Wake for Nobody {
    fn wake(&self) {}
}

/// Les vues du post `back` jours avant, du compte `rank`.
#[allow(clippy::cast_precision_loss)]
fn views(rank: i64, base: f64, back: i64) -> (usize, i64, f64) {
    let text = usize::try_from((back + rank) % 6).unwrap_or_default();
    let (hour, timing) = HOURS[usize::try_from((back / 2 + rank) % 4).unwrap_or_default()];
    let wave = 1.0 + 0.25 * ((back as f64) * 0.7 + rank as f64).sin();
    // Le tuto en trois étapes monte ces deux dernières semaines.
    let rising = if back < 14 && text == 4 { 3.2 } else { 1.0 };
    // rire.au.bureau lance une nouvelle série il y a 20 jours : son
    // ordinaire change de niveau (SV-461).
    let series = if rank == 2 && back < 20 { 2.4 } else { 1.0 };
    (
        text,
        hour,
        (base * TEXTS[text].1 * timing * wave * rising * series * worn(rank, back)).round(),
    )
}

/// cuisine.rapide fait des « avant / après » huit jours de suite tous les
/// 40 jours : depuis deux mois, chaque répétition rapprochée rend 20 % de
/// moins (SV-461).
fn worn(rank: i64, back: i64) -> f64 {
    if rank == 0 && back % 40 < 8 && back < 60 {
        0.8_f64.powi(i32::try_from(7 - back % 40).unwrap_or_default())
    } else {
        1.0
    }
}

/// Les posts des 90 derniers jours, chacun avec sa fiche et ses compteurs,
/// et un post tout neuf qui monte relève après relève.
fn edges() -> Vec<Value> {
    let midnight = start() - start().rem_euclid(DAY);
    let mut edges = vec![node(
        ("tt1", 0),
        start() - 1_800,
        0,
        grown(FRESH, now() - start() + 1_800),
    )];
    for (rank, (id, _, _, _, base, every)) in ACCOUNTS.iter().enumerate() {
        for back in (1..90).filter(|back| back % every == 0) {
            let rank = i64::try_from(rank).unwrap_or_default();
            let (text, hour, views) = views(rank, *base, back);
            // Paris est à UTC + 1 h l'hiver.
            let sent = midnight - back * DAY + (hour - 1) * HOUR;
            let career = career(rank, back, views);
            edges.push(node((id, back), sent, text, grown(career, now() - sent)));
        }
    }
    edges
}

/// Le post `back` jours avant du compte `id`, publié à `sent`.
#[allow(clippy::cast_precision_loss)]
fn node(post: (&str, i64), sent: i64, text: usize, views: f64) -> Value {
    let (id, back) = post;
    let kind = if id == "li1" { "image" } else { "video" };
    // L'engagement suit le texte : une question fait commenter.
    let rate = 0.03 + 0.008 * (5 - text) as f64;
    json!({ "node": {
        "id": format!("{id}-{back}"), "channelId": id, "sentAt": rfc3339(sent),
        "text": TEXTS[text].0, "externalLink": format!("https://exemple.fr/{id}/{back}"),
        "assets": [{ "type": kind, "mimeType": format!("{kind}/mp4") }],
        "metrics": [
            { "type": "views", "value": views, "unit": "count" },
            { "type": "likes", "value": (views * rate).round(), "unit": "count" },
            { "type": "comments", "value": (views * rate / 6.0).round(), "unit": "count" },
            { "type": "shares", "value": (views * rate / 9.0).round(), "unit": "count" },
        ],
    } })
}

/// Le faux Buffer.
pub(super) struct Rich;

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
                    .map(|(id, name, network, ..)| {
                        json!({ "id": id, "name": name, "service": network, "isDisconnected": false })
                    })
                    .collect();
                json!({ "channels": channels })
            } else if query.contains("posts(") {
                json!({ "posts": { "edges": edges(), "pageInfo": { "hasNextPage": false } } })
            } else {
                json!({ "account": { "organizations": [{ "id": "org" }] } })
            };
            Ok(json!({ "data": data }).to_string().into_bytes())
        })
    }
}

/// Ce que l'agent rend pour les posts de cuisine.rapide : le format, le
/// ton et l'appel, et l'accroche des textes que les règles ne devinent
/// pas.
pub(super) fn reply() -> String {
    let labels: Vec<Value> = (1..90)
        .map(|back| {
            let text = usize::try_from(back % 6).unwrap_or_default();
            let format = match (back % 40 < 8, text == 4) {
                (true, _) => "before-after",
                (false, true) => "top-list",
                (false, false) => "tutorial",
            };
            let cta = if back % 3 == 0 { "save" } else { "follow" };
            let mut label = json!({ "post": format!("tt1-{back}"), "format": format,
                "tone": "educational", "cta": cta });
            if text == 5 {
                label["hook"] = json!("result-first");
            }
            label
        })
        .collect();
    json!({ "version": 1, "labels": labels }).to_string()
}
