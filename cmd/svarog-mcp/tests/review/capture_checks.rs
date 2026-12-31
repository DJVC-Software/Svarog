//! Les images du contrôle du mix (SV-450) et des conseils avant de
//! publier (SV-439) : l'onglet « Contrôle » du projet de test ouvert,
//! « Contrôler » cliqué, le son du montage rendu et mesuré par le vrai
//! serveur ; les alertes dans le panneau, la pastille sur « Exporter »,
//! puis la section « Avant de publier » pour `TikTok`, le réseau par
//! défaut. La voix du projet est un sinus à pleine échelle : la sonie et
//! la crête vraie y sont hors des seuils. Les onglets du panneau tiennent
//! sur une ligne. En grande fenêtre et en 1280 × 720 : ce que
//! `just capture` écrit dans `target/captures/controle.png` et
//! `controle-1280.png`. Puis la prévision du brouillon (SV-463), le
//! fichier de prévision posé dans le cache du serveur comme Diffusion
//! l'écrirait : `controle-prevision.png` et sa version 1280,
//! `controle-prevision-creneau.png` après un clic sur le levier du
//! créneau, qui le prévoit (SV-480), et `controle-prevision-silence.png`
//! sous trente posts terminés. Et `controle-originalite.png` : la liste
//! des posts publiés posée dans le cache comme Diffusion l'écrirait, un
//! post `TikTok` venu du projet de test, les conseils du filigrane et de
//! l'originalité en vue (SV-439).

use std::error::Error as StdError;
use std::path::Path;
use std::time::Duration;

use egui::accesskit::Role;
use egui::vec2;
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::SystemFont;

use super::paint::Painter;
use super::patience::{busy, patiently};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu du son du projet de test et sa mesure attendent au plus.
const RENDERING: Duration = Duration::from_secs(300);

/// Un fichier de prévision `TikTok` : 42 posts terminés, la durée et
/// les sous-titres avec un levier, l'accroche d'une ouverture qui n'en a
/// pas (SV-480), et le meilleur créneau, sans créneau prévu.
const FORECASTS: &str = r#"{"networks":[{"network":"tiktok","posts":42,"explained":0.14,
"base":0.05,"spread":[-0.62,0.02,0.81],"knobs":[
{"knob":"duration","levels":[
 {"name":"moins de 15 s","min":0,"max":15,"mean":-0.12,
  "lever":{"to":"15 à 30 s","effect":1.58,"low":1.29,"high":1.94,"word":"probable"}},
 {"name":"15 à 30 s","min":15,"max":30,"mean":0.33},{"mean":0.0}]},
{"knob":"subtitles","levels":[
 {"name":"avec","value":true,"mean":0.09},
 {"name":"sans","value":false,"mean":-0.09,
  "lever":{"to":"avec","effect":1.21,"low":1.07,"high":1.37,"word":"probable"}},{"mean":0.0}]},
{"knob":"hook","levels":[{"name":"question","mean":0.2},
 {"absent":true,"mean":-0.08,
  "lever":{"to":"question","effect":1.32,"low":1.12,"high":1.55,"word":"probable"}},{"mean":0.0}]},
{"knob":"slot","levels":[
 {"name":"mardi 18–21 h","day":1,"min":18,"max":21,"mean":0.3},{"mean":0.0,
  "lever":{"to":"mardi 18–21 h","effect":1.44,"low":1.19,"high":1.74,"word":"solide"}}]}],
"hooks":[{"id":"question","name":"Question directe","cues":{"starts":["pourquoi"],"question":true}}]}]}"#;
/// Le même, sous trente posts terminés.
const SCARCE: &str = r#"{"networks":[{"network":"tiktok","posts":12,"silent":"too_few_posts"}]}"#;

/// Le panneau, le contrôle rendu, peints dans `picture`.
fn checked(screen: [f32; 2], tag: &str, picture: &str) -> Result<(), Box<dyn StdError>> {
    shot(screen, (tag, picture), Cache::default())
}

/// Ce que le cache du serveur porte avant le contrôle : le fichier de
/// prévision, le levier du créneau à cliquer, la liste des posts publiés.
#[derive(Default, Clone, Copy)]
struct Cache<'a> {
    forecasts: Option<&'a str>,
    planned: bool,
    published: bool,
}

/// Le panneau, le fichier de prévision `forecasts` posé, la prévision
/// montrée, peints dans `picture`.
fn foreseen(screen: [f32; 2], tag: &str, picture: &str, forecasts: &str) -> TestResult {
    let cache = Cache {
        forecasts: Some(forecasts),
        ..Cache::default()
    };
    shot(screen, (tag, picture), cache)
}

/// Le levier du créneau cliqué, et le contrôle refait pour ce créneau.
fn planned(shown: &mut Shown) -> TestResult {
    shown
        .harness
        .get_by_label_contains("Créneau : mardi 18–21 h")
        .click_accesskit();
    shown.harness.step();
    shown.until_within(RENDERING, |shown| {
        let gone = (shown.harness)
            .query_by_label_contains("Créneau : mardi 18–21 h")
            .is_none();
        !busy(shown) && gone
    })
}

type TestResult = Result<(), Box<dyn StdError>>;

/// L'onglet « Contrôle » ouvert, « Contrôler » cliqué, jusqu'aux
/// mesures et aux conseils.
fn run(shown: &mut Shown) -> TestResult {
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Contrôle")
        .click();
    shown.harness.step();
    shown
        .harness
        .get_by_role_and_label(Role::Button, "Contrôler")
        .click();
    shown.harness.step();
    shown.until_within(RENDERING, |shown| {
        let said = |label: &str| {
            shown
                .harness
                .query_all_by_label_contains(label)
                .next()
                .is_some()
        };
        !busy(shown) && said("LUFS") && said("consensus 2026")
    })
}

/// Le contrôle rendu, la prévision écrite par `cache` s'il y en a une,
/// et montrée ; le créneau prévu par son levier si on le demande ; les
/// conseils de provenance en vue si la liste des posts publiés est posée.
fn shot(screen: [f32; 2], (tag, picture): (&str, &str), cache: Cache<'_>) -> TestResult {
    let site = Site::new(tag)?;
    if !montage::write(&site, tag)? {
        return Ok(());
    }
    seed(&site, cache)?;
    let (runtime, painter) = (Bounded::new()?, Painter::default());
    let builder = Harness::builder()
        .with_size(vec2(screen[0], screen[1]))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    patiently(&mut shown, |shown| shown.shows("Voix") && !busy(shown))?;
    run(&mut shown)?;
    framed(&mut shown, cache)?;
    for _ in 0..4 {
        shown.harness.step();
    }
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(picture);
    painter.paint(&shown.harness).save(&path)
}

/// Les fichiers que Diffusion aurait écrits dans le cache du serveur.
fn seed(site: &Site, cache: Cache<'_>) -> TestResult {
    let dir = site.dir.join("cache").join("analyse");
    std::fs::create_dir_all(&dir)?;
    if let Some(forecasts) = cache.forecasts {
        std::fs::write(dir.join("prevision.json"), forecasts)?;
    }
    if cache.published {
        let project = site.project().to_string_lossy().into_owned();
        let posts = serde_json::json!({ "posts": [
            { "network": "TikTok", "day": "12/12/2026", "project": project },
        ]});
        std::fs::write(dir.join("publies.json"), posts.to_string())?;
    }
    Ok(())
}

/// Ce que l'image doit montrer : les conseils de provenance, le créneau
/// prévu par son levier, ou la prévision.
fn framed(shown: &mut Shown, cache: Cache<'_>) -> TestResult {
    match cache {
        Cache {
            published: true, ..
        } => {
            let tip = shown.harness.get_by_label_contains("Originalité");
            tip.scroll_to_me();
        }
        Cache { planned: true, .. } => {
            planned(shown)?;
            shown.harness.get_by_label("Créneau prévu").scroll_to_me();
        }
        Cache {
            forecasts: Some(_), ..
        } => {
            let heading = shown
                .harness
                .get_by_label_contains("Prévision sur tes posts");
            heading.scroll_to_me();
        }
        Cache { .. } => {}
    }
    Ok(())
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_mix_check_is_written_as_pictures() -> Result<(), Box<dyn StdError>> {
    checked(
        [1600.0, 900.0],
        "capture-controle",
        "../../target/captures/controle.png",
    )?;
    checked(
        [1280.0, 720.0],
        "capture-controle-1280",
        "../../target/captures/controle-1280.png",
    )
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_draft_forecast_is_written_as_pictures() -> TestResult {
    foreseen(
        [1600.0, 900.0],
        "capture-prevision",
        "../../target/captures/controle-prevision.png",
        FORECASTS,
    )?;
    foreseen(
        [1280.0, 720.0],
        "capture-prevision-1280",
        "../../target/captures/controle-prevision-1280.png",
        FORECASTS,
    )?;
    shot(
        [1600.0, 900.0],
        (
            "capture-prevision-creneau",
            "../../target/captures/controle-prevision-creneau.png",
        ),
        Cache {
            forecasts: Some(FORECASTS),
            planned: true,
            published: false,
        },
    )?;
    foreseen(
        [1600.0, 900.0],
        "capture-prevision-silence",
        "../../target/captures/controle-prevision-silence.png",
        SCARCE,
    )
}

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_provenance_tips_are_written_as_a_picture() -> TestResult {
    let cache = Cache {
        published: true,
        ..Cache::default()
    };
    shot(
        [1600.0, 900.0],
        (
            "capture-originalite",
            "../../target/captures/controle-originalite.png",
        ),
        cache,
    )
}
