//! Les images de l'accueil (SV-355, SV-415) que `just capture` écrit dans
//! `target/captures/` : grande fenêtre, 1280 × 720 et petite fenêtre, avec
//! trois projets récents dont un introuvable et deux affiches ; puis le
//! panneau du projet neuf déplié, en 1280 × 720 (`docs/design/README.md`
//! § 10).

use std::error::Error as StdError;
use std::path::Path;

use egui::{Key, Modifiers, Vec2, vec2};
use egui_kittest::Harness;
use egui_kittest::kittest::Queryable;
use svarog_review::{ProjectPath, Recent, Shot, Start, SystemFont, keep_poster};
use svarog_timeline::Timecode;

use super::paint::Painter;
use super::welcome::Welcomed;
use super::{Bounded, Site};

/// Les fenêtres capturées, et le nom de leur image.
const SIZES: [(f32, f32, &str); 3] = [
    (1600.0, 900.0, "accueil"),
    (1280.0, 720.0, "accueil-1280"),
    (720.0, 480.0, "accueil-petite"),
];

/// Une image d'épreuve pour une affiche : un dégradé de `from` à `to`.
fn gradient(from: [u8; 3], to: [u8; 3]) -> Shot {
    let (width, height) = (320_u32, 180_u32);
    let mut rgba = Vec::new();
    for _ in 0..height {
        for x in 0..width {
            let mix = |a: u8, b: u8| {
                let a = u32::from(a) * (width - x) + u32::from(b) * x;
                u8::try_from(a / width).unwrap_or(u8::MAX)
            };
            rgba.extend([
                mix(from[0], to[0]),
                mix(from[1], to[1]),
                mix(from[2], to[2]),
                255,
            ]);
        }
    }
    Shot {
        at: Timecode::ZERO,
        width,
        height,
        rgba,
    }
}

/// Ce que l'accueil reçoit : trois récents, le dernier introuvable, les
/// deux premiers avec leur affiche ; les dossiers du site.
fn start(site: &Site) -> Result<Start, Box<dyn StdError>> {
    let posters = site.dir.join("affiches");
    let shots = [
        gradient([30, 60, 120], [200, 120, 60]),
        gradient([20, 90, 70], [220, 220, 120]),
    ];
    let mut recents = Vec::new();
    for (rank, name) in ["Entretien avec Ana", "Extrait vertical", "Ancien montage"]
        .iter()
        .enumerate()
    {
        let path = ProjectPath::new(site.root.join(format!("{name}.svarog")))?;
        if let Some(shot) = shots.get(rank) {
            std::fs::write(path.as_str(), "{}")?;
            keep_poster(&posters, &path, shot)?;
        }
        recents.push(Recent {
            path,
            opened: Some(1_798_027_200 - 86_400 * 9 * rank as u64),
            missing: rank == 2,
        });
    }
    Ok(Start {
        recents,
        videos: Some(site.root.clone()),
        home: site.root.parent().map(Path::to_path_buf),
        posters: Some(posters),
    })
}

/// L'accueil de `site`, à `screen`, à la police du poste, écrit sous
/// `name` une fois `prepare` joué.
fn picture(
    site: &Site,
    screen: Vec2,
    name: &str,
    prepare: impl FnOnce(&mut Welcomed),
) -> Result<(), Box<dyn StdError>> {
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(screen)
        .renderer(painter.clone());
    let mut welcomed = Welcomed::open(site, &runtime, start(site)?, builder)?;
    svarog_review::apply(&welcomed.harness.ctx, SystemFont::detect()?);
    // La police posée se charge à l'image suivante, et la mise en page
    // s'y fait sur ses mesures.
    welcomed.harness.run_steps(3);
    prepare(&mut welcomed);
    welcomed.harness.run_steps(3);
    let path = Path::new(env!("CARGO_MANIFEST_DIR"))
        .join("../../target/captures")
        .join(format!("{name}.png"));
    painter.paint(&welcomed.harness).save(&path)
}

/// L'accueil tel que le binaire l'ouvre, sans argument, avec trois projets
/// récents, à trois tailles ; puis le projet neuf déplié, et le menu
/// Fichier ouvert.
#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_welcome_is_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-accueil")?;
    for (width, height, name) in SIZES {
        picture(&site, vec2(width, height), name, |_| {})?;
    }
    picture(&site, vec2(1280.0, 720.0), "accueil-nouveau", |welcomed| {
        welcomed
            .harness
            .key_press_modifiers(Modifiers::COMMAND, Key::N);
    })?;
    // Le menu Fichier ouvert (SV-418).
    picture(&site, vec2(1280.0, 720.0), "accueil-menu", |welcomed| {
        welcomed.harness.get_by_label("Fichier").click();
    })
}
