//! Les sous-titres posés par le moniteur pendant la lecture (SV-479) : la
//! langue du projet de test incrustée sous « `TikTok` », mot à mot, lue
//! sous les pistes, puis le montage lu jusqu'à la deuxième réplique, sur
//! deux lignes ; ce que `just capture` écrit dans
//! `target/captures/sous-titres-direct.png`. Les morceaux de la lecture
//! n'en portent aucun : ce qu'on voit, c'est la fenêtre qui le dessine.

use std::error::Error as StdError;
use std::path::Path;
use std::sync::Arc;
use std::time::Duration;

use egui::{Key, vec2};
use egui_kittest::Harness;
use serde_json::json;
use svarog_render::FontIndex;
use svarog_review::SystemFont;
use svarog_timeline::Timecode;

use super::paint::Painter;
use super::shared_subtitles::{attach_burnt, read_and_choose};
use super::shown::Shown;
use super::{Bounded, Site, montage};

/// Ce qu'un rendu du projet de test attend au plus.
const RENDERING: Duration = Duration::from_secs(180);

/// Où `just capture` dépose l'image.
const PICTURE: &str = "../../target/captures/sous-titres-direct.png";

#[test]
#[ignore = "un outil, lancé par `just capture` : l'image se regarde, elle ne se juge pas (SV-248)"]
fn the_live_subtitles_are_written_as_a_picture() -> Result<(), Box<dyn StdError>> {
    let site = Site::new("capture-sous-titres-direct")?;
    if !montage::write(&site, "capture-sous-titres-direct")? {
        return Ok(());
    }
    let karaoke = json!({ "words_per_group": 3, "accent": "#ffd400ff",
        "scale_percent": 115, "entrance": "pop" });
    let style = json!({ "font": "Liberation Sans", "size": 64, "margin": 60,
        "preset": "tiktok", "karaoke": karaoke });
    attach_burnt(&site, &style)?;
    let runtime = Bounded::new()?;
    let painter = Painter::default();
    let builder = Harness::builder()
        .with_size(vec2(1600.0, 900.0))
        .renderer(painter.clone());
    let mut shown = Shown::built(&site, site.server(), &runtime, builder)?;
    let window = shown.harness.state_mut().as_mut().ok_or("aucune fenêtre")?;
    window.draw_titles(Arc::new(FontIndex::detect()));
    svarog_review::apply(&shown.harness.ctx, SystemFont::detect()?);
    shown.until_shown("Médias")?;
    read_and_choose(&mut shown, "Bienvenue.")?;
    shown.harness.key_press(Key::Space);
    let at = Timecode::new(4, 1)?;
    shown.until_within(RENDERING, |shown| {
        let window = shown.harness.state().as_ref();
        let shot = window.and_then(|window| window.playing());
        shot.is_some_and(|(shot, _)| shot.at >= at)
    })?;
    let path = Path::new(env!("CARGO_MANIFEST_DIR")).join(PICTURE);
    painter.paint(&shown.harness).save(&path)
}
