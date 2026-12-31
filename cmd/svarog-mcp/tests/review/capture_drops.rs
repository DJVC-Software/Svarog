//! Les images des décrochages (SV-464), sur le faux Buffer riche de la
//! capture de l'Analyse : une première fenêtre écrit le fichier de
//! Diffusion ; on relie chaque post de `TikTok`, d'Instagram et de `YouTube`
//! à un montage tiré au sort, avec sa courbe de rétention, où un silence
//! fait partir deux fois plus de spectateurs dans la seconde qui suit ; la
//! seconde fenêtre le relit. Ce que `just capture` écrit dans
//! `target/captures/` : `diffusion-analyse-decrochages.png` et
//! `diffusion-analyse-post-courbe.png`, chacune aussi en -1280, puis
//! `timeline-retention.png`, la bande au-dessus des pistes du montage de
//! test, dont un post a décroché juste après la deuxième coupe.

use std::error::Error as StdError;
use std::fs;
use std::io;
use std::path::Path;
use std::sync::{Arc, Mutex, PoisonError};

use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use serde_json::{Value, json};
use svarog_review::{ProjectPath, SystemFont, Tabs};

use super::capture_analysis::rich::tick;
use super::capture_analysis::{folder, reach, save, shown};
use super::paint::Painter;
use super::shown::Shown;
use super::{Bounded, Site, montage};

type TestResult = Result<(), Box<dyn StdError>>;

/// Les tailles de fenêtre capturées, et le suffixe de leurs images.
const SCREENS: [([f32; 2], &str); 2] = [([1600.0, 900.0], ""), ([1280.0, 720.0], "-1280")];
/// Les comptes dont les posts sont reliés à un montage.
const LINKED: [&str; 4] = ["tt1", "ig1", "tt2", "yt1"];

/// Le fichier de Diffusion, en mémoire, partagé entre les deux fenêtres.
#[derive(Clone, Debug, Default)]
struct Jar(Arc<Mutex<Vec<u8>>>);

impl Jar {
    fn file(&self) -> Result<Value, serde_json::Error> {
        serde_json::from_slice(&self.0.lock().unwrap_or_else(PoisonError::into_inner))
    }

    fn keep(&self, file: &Value) -> Result<(), serde_json::Error> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = serde_json::to_vec(file)?;
        Ok(())
    }

    /// Relie les posts des comptes [`LINKED`] à un montage et leur donne une
    /// courbe ; le plus récent de `tt1` est le montage `test`, s'il y en a un.
    fn furnish(&self, test: Option<&Path>) -> TestResult {
        let mut file = self.file()?;
        let entries = file["archive"]["entries"]
            .as_array()
            .ok_or("pas de posts")?;
        let mut posts: Vec<(String, i64)> = entries
            .iter()
            .filter(|entry| LINKED.contains(&entry["post"]["account"].as_str().unwrap_or_default()))
            .filter_map(|entry| {
                Some((
                    entry["key"].as_str()?.to_owned(),
                    entry["post"]["at"].as_i64()?,
                ))
            })
            .collect();
        posts.sort_by_key(|(_, at)| std::cmp::Reverse(*at));
        let (mut links, mut curves) = (Vec::new(), serde_json::Map::new());
        for (rank, (key, _)) in posts.iter().enumerate() {
            let mut draw = Draw(464 + u64::try_from(rank)?);
            let (project, moments, curve) = match test.filter(|_| rank == 0) {
                Some(test) => (test.to_path_buf(), tested(), test_curve()),
                None => drawn(&mut draw, key),
            };
            let seconds = f64::from(u32::try_from(curve.len().saturating_sub(1))?);
            links.push(json!({ "post": key, "file": format!("/videos/{key}.mp4"),
                "video": { "project": project, "seconds": seconds, "moments": moments } }));
            curves.insert(key.clone(), json!(curve));
        }
        file["archive"]["links"] = json!(links);
        file["archive"]["curves"] = Value::Object(curves);
        self.keep(&file)?;
        Ok(())
    }
}

impl svarog_review::Stash for Jar {
    fn read(&self) -> Vec<u8> {
        self.0
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    fn write(&self, bytes: &[u8]) -> io::Result<()> {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = bytes.to_vec();
        Ok(())
    }
}

/// Le tirage de la capture (`SplitMix64`).
struct Draw(u64);

impl Draw {
    #[expect(clippy::cast_precision_loss, reason = "53 bits suffisent")]
    fn next(&mut self) -> f64 {
        self.0 = self.0.wrapping_add(0x9e37_79b9_7f4a_7c15);
        let mut z = self.0;
        z = (z ^ (z >> 30)).wrapping_mul(0xbf58_476d_1ce4_e5b9);
        z = (z ^ (z >> 27)).wrapping_mul(0x94d0_49bb_1331_11eb);
        ((z ^ (z >> 31)) >> 11) as f64 / (1_u64 << 53) as f64
    }

    fn normal(&mut self) -> f64 {
        let (a, b) = (self.next().max(1e-12), self.next());
        (-2.0 * a.ln()).sqrt() * (std::f64::consts::TAU * b).cos()
    }
}

/// Un montage tiré au sort pour le post `key` : des coupes tous les 2 à
/// 5 s, deux titres, trois silences ; et sa courbe, où le silence fait
/// partir deux fois plus.
fn drawn(draw: &mut Draw, key: &str) -> (std::path::PathBuf, Value, Vec<f64>) {
    let length = 20.0 + 40.0 * draw.next();
    let mut moments: Vec<(f64, &str)> = Vec::new();
    let mut at = 1.0 + 3.0 * draw.next();
    while at < length - 1.0 {
        moments.push((at, "cut"));
        at += 2.0 + 3.0 * draw.next();
    }
    for kind in ["text", "text", "silence", "silence", "silence"] {
        moments.push((1.0 + (length - 3.0) * draw.next(), kind));
    }
    moments.sort_by(|a, b| a.0.total_cmp(&b.0));
    let silences: Vec<f64> = (moments.iter().filter(|(_, kind)| *kind == "silence"))
        .map(|(at, _)| *at)
        .collect();
    let curve = retention(draw, length, &silences);
    let project = std::path::PathBuf::from(format!("/projets/{key}.svarog"));
    (project, json!(moments), curve)
}

/// La part restée à chaque seconde, au millième : 30 % de départ dans la
/// première seconde, puis une pente qui s'adoucit, bruitée, deux fois plus
/// raide dans la seconde qui suit chaque instant de `struck`.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "une durée positive de quelques centaines de dixièmes"
)]
fn retention(draw: &mut Draw, length: f64, struck: &[f64]) -> Vec<f64> {
    let (mut held, mut noise, mut curve) = (1.0_f64, 1.0, Vec::new());
    for tenth in 0..=(length * 10.0) as u32 {
        let t = f64::from(tenth) / 10.0;
        if tenth % 10 == 0 {
            curve.push((held * 1000.0).round() / 1000.0);
            noise = (0.35 * draw.normal()).exp();
        }
        let base = if t < 1.0 {
            0.30
        } else {
            0.012 + 0.05 * (-t / 6.0).exp()
        };
        let hit = struck.iter().any(|at| (*at..at + 1.0).contains(&t));
        held *= 1.0 - base * noise * if hit { 0.2 } else { 0.1 };
    }
    curve
}

/// Les gestes du montage de test : ses plans à 3 et 6 s, son titre de 0
/// à 2 s, sa voix de 1 à 11 s.
fn tested() -> Value {
    json!([[3.0, "cut"], [6.0, "cut"]])
}

/// La courbe du post du montage de test : 12 s, une pente régulière, et
/// 9 points perdus juste après la coupe de 6 s.
fn test_curve() -> Vec<f64> {
    let mut held = 1.0_f64;
    (0..=12)
        .map(|second| {
            let now = held;
            held *= match second {
                0 => 0.72,
                6 => 0.86,
                _ => 0.975,
            };
            (now * 1000.0).round() / 1000.0
        })
        .collect()
}

/// L'Analyse en `size`, ses posts reliés et pourvus de leur courbe.
fn furnished(
    runtime: &Bounded,
    size: [f32; 2],
    dir: &Path,
    test: Option<&Path>,
) -> Result<(Harness<'static, Tabs>, Painter), Box<dyn StdError>> {
    let jar = Jar::default();
    drop(shown(runtime, size, dir, Box::new(jar.clone()))?);
    jar.furnish(test)?;
    shown(runtime, size, dir, Box::new(jar))
}

/// Ouvre le premier post du tableau.
fn open_first(harness: &mut Harness<'_, Tabs>) {
    // Le texte du faux Buffer, que le tableau coupe à 48 caractères.
    let text = "Pourquoi personne ne t'a jamais dit ça ? #astuce";
    let shown: String = text.chars().take(48).collect();
    for _ in 0..2 {
        if let Some(node) = harness.get_all_by_label(&shown).next() {
            node.scroll_to_me();
            node.click();
        }
        for _ in 0..3 {
            harness.step();
        }
    }
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_drops_are_written_as_pictures() -> TestResult {
    for (size, suffix) in SCREENS {
        let runtime = Bounded::new()?;
        let dir = folder()?;
        tick(true);
        let (mut harness, painter) = furnished(&runtime, size, &dir, None)?;
        reach(&mut harness, "Où on décroche dans le montage");
        save(&painter, &harness, "diffusion-analyse-decrochages", suffix)?;
        open_first(&mut harness);
        reach(&mut harness, "Rétention seconde par seconde");
        save(&painter, &harness, "diffusion-analyse-post-courbe", suffix)?;
        fs::remove_dir_all(&dir)?;
    }
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_retention_band_is_written_as_a_picture() -> TestResult {
    let test = "capture-retention";
    let site = Site::new(test)?;
    if !montage::write(&site, test)? {
        return Ok(());
    }
    let runtime = Bounded::new()?;
    let dir = folder()?;
    tick(true);
    let (tabs, _) = furnished(&runtime, [1600.0, 900.0], &dir, Some(&site.project()))?;
    let curves = tabs.state().curves();
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.know_project(&ProjectPath::new(site.project())?);
    window.know_curves(&curves);
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("V1")?;
    shown.harness.get_by_label("Décrochage à 0:06").hover();
    // Le temps que la bulle du survol paraisse.
    for _ in 0..90 {
        shown.harness.step();
    }
    let path =
        Path::new(env!("CARGO_MANIFEST_DIR")).join("../../target/captures/timeline-retention.png");
    painter.paint(&shown.harness).save(&path)?;
    fs::remove_dir_all(&dir)?;
    Ok(())
}
