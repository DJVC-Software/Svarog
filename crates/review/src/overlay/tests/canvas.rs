//! Une toile noire en 1920 × 1080 et ce qui s'y pose : un calque rendu par
//! ffmpeg, du graphe même de l'export, ou dessiné par la fenêtre ; puis ce
//! qu'on y mesure.
//!
//! Sur du noir, tout pixel coloré vient du titre.

use std::error::Error;
use std::fs;
use std::num::NonZeroU32;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::{Arc, OnceLock};

use svarog_media::MediaIndex;
use svarog_render::{Assets, FilterGraph, FontIndex, Input, compile};
use svarog_timeline::{
    FrameRate, Rgba, TextLayer, TextStyle, TimeRange, Timecode, Timeline, TimelineSettings,
    TrackKind,
};

use super::super::Overlay;

pub(super) type Built<T> = Result<T, Box<dyn Error>>;

/// Le cadre des mesures : celui d'un épisode.
pub(super) const FRAME: (u32, u32) = (1920, 1080);

/// Les polices des mesures, la première du poste servant : chaque runner
/// de la CI en porte une (`cmd/svarog-mcp/tests/review/montage.rs`).
const FAMILIES: [&str; 4] = ["Liberation Sans", "Arial", "DejaVu Sans", "Noto Sans"];

/// Les polices du poste et la famille des mesures, lues une fois.
static CHOSEN: OnceLock<(Arc<FontIndex>, Option<&'static str>)> = OnceLock::new();

fn chosen() -> &'static (Arc<FontIndex>, Option<&'static str>) {
    CHOSEN.get_or_init(|| {
        let fonts = FontIndex::detect();
        let family = FAMILIES
            .into_iter()
            .find(|family| fonts.resolve(family).is_some());
        (Arc::new(fonts), family)
    })
}

/// La famille des mesures.
pub(super) fn family() -> &'static str {
    chosen().1.unwrap_or(FAMILIES[0])
}

/// Une trame `rgb24`, ligne par ligne.
pub(super) struct Picture(pub(super) Vec<u8>);

/// Un rectangle de pixels : gauche, haut, droite et bas, inclus.
pub(super) type Bounds = (usize, usize, usize, usize);

impl Picture {
    /// Les pixels que `keep` retient, en `(x, y)`.
    pub(super) fn points(&self, keep: impl Fn([u8; 3]) -> bool) -> Vec<(usize, usize)> {
        let width = FRAME.0 as usize;
        self.0
            .as_chunks::<3>()
            .0
            .iter()
            .enumerate()
            .filter(|(_, rgb)| keep([rgb[0], rgb[1], rgb[2]]))
            .map(|(at, _)| (at % width, at / width))
            .collect()
    }

    /// Le rectangle des pixels que `keep` retient.
    pub(super) fn bounds(&self, keep: impl Fn([u8; 3]) -> bool) -> Option<Bounds> {
        let points = self.points(keep);
        let xs = points.iter().map(|p| p.0);
        let ys = points.iter().map(|p| p.1);
        Some((xs.clone().min()?, ys.clone().min()?, xs.max()?, ys.max()?))
    }

    /// Les bandes de lignes où `keep` retient au moins un pixel : une par
    /// ligne de texte.
    pub(super) fn bands(&self, keep: impl Fn([u8; 3]) -> bool) -> Vec<(usize, usize)> {
        let mut rows: Vec<usize> = self.points(keep).into_iter().map(|p| p.1).collect();
        rows.sort_unstable();
        rows.dedup();
        let mut bands: Vec<(usize, usize)> = Vec::new();
        for row in rows {
            match bands.last_mut() {
                Some(band) if band.1 + 1 >= row => band.1 = row,
                _ => bands.push((row, row)),
            }
        }
        bands
    }
}

/// Les polices du poste, si l'une des familles des mesures y est ;
/// `None` sinon (une erreur sous `SVAROG_REQUIRE_FFMPEG`).
pub(super) fn fonts() -> Built<Option<Arc<FontIndex>>> {
    let (fonts, family) = chosen();
    if family.is_some() {
        return Ok(Some(Arc::clone(fonts)));
    }
    if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_some() {
        return Err(format!("aucune de {FAMILIES:?} sur ce poste").into());
    }
    Ok(None)
}

/// Un style blanc de `size` pixels dans la famille des mesures.
pub(super) fn style(size: u16) -> TextStyle {
    TextStyle {
        font_family: family().to_owned(),
        size_px: size,
        color: Rgba {
            r: 255,
            g: 255,
            b: 255,
            a: 255,
        },
        outline: None,
        background: None,
        align: svarog_timeline::Align::Center,
        finish: svarog_timeline::Finish::default(),
    }
}

/// Une seconde de montage, `layer` posé dessus de bout en bout.
pub(super) fn montage(layer: TextLayer) -> Built<Timeline> {
    let base = NonZeroU32::new(48_000).ok_or("base nulle")?;
    let settings = TimelineSettings::new(base, FrameRate::FPS_25, FRAME)?;
    let mut timeline = Timeline::new(settings);
    timeline.add_track(TrackKind::Video, "V1")?;
    let titles = timeline.add_track(TrackKind::Text, "Titres")?;
    let mut layer = layer;
    layer.id = timeline.fresh()?;
    layer.range = TimeRange::new(Timecode::ZERO, Timecode::new(1, 1)?)?;
    timeline.add_layer(titles, layer)?;
    Ok(timeline)
}

/// La trame d'une demi-seconde de `timeline` rendue par ffmpeg, du graphe
/// de l'export ; `None` sans ffmpeg.
pub(super) fn rendered(
    timeline: &Timeline,
    fonts: &FontIndex,
    name: &str,
) -> Built<Option<Picture>> {
    let media = MediaIndex::default();
    let graph = compile(
        timeline,
        Assets {
            media: &media,
            fonts,
            effects: svarog_render::EffectBook::none(),
        },
        None,
        None,
    )?;
    let dir = std::env::temp_dir().join(format!("svarog-overlay-{}-{name}", std::process::id()));
    fs::create_dir_all(&dir)?;
    let (script, raw) = (dir.join("graphe.txt"), dir.join("trame.rgb"));
    fs::write(&script, graph.to_string())?;
    let status = match command(&graph, &script, &raw)?
        .stdin(Stdio::null())
        .status()
    {
        Ok(status) => status,
        Err(_) if std::env::var_os("SVAROG_REQUIRE_FFMPEG").is_none() => return Ok(None),
        Err(error) => return Err(error.into()),
    };
    if !status.success() {
        return Err(format!("ffmpeg : {status}").into());
    }
    let picture = Picture(fs::read(&raw)?);
    let _ = fs::remove_dir_all(&dir);
    Ok(Some(picture))
}

/// La commande ffmpeg qui joue `graph`, écrit dans `script`, et pose sa
/// trame de la demi-seconde dans `raw`.
fn command(graph: &FilterGraph, script: &Path, raw: &Path) -> Built<Command> {
    let mut command = Command::new("ffmpeg");
    command.args(["-hide_banner", "-nostdin", "-v", "error", "-y"]);
    for input in &graph.inputs {
        match input {
            Input::Lavfi(description) => command.args(["-f", "lavfi", "-i", description]),
            Input::File(path) => command.arg("-i").arg(path),
            _ => return Err("une entrée inattendue".into()),
        };
    }
    command.arg("-/filter_complex").arg(script);
    command.args([
        "-map",
        &graph.outputs.0.to_string(),
        "-ss",
        "0.5",
        "-frames:v",
        "1",
    ]);
    command
        .args(["-f", "rawvideo", "-pix_fmt", "rgb24"])
        .arg(raw);
    command.args(["-map", &graph.outputs.1.to_string(), "-f", "null", "-"]);
    Ok(command)
}

/// Les titres de `timeline` à la demi-seconde, posés par la fenêtre sur du
/// noir.
pub(super) fn drawn(timeline: &Timeline, fonts: Arc<FontIndex>) -> Built<Picture> {
    let scene = crate::player::fixture::scene_of(timeline)?;
    let mut overlay = Overlay::new(fonts);
    let shown = super::super::Shown {
        scene: &scene,
        at: Timecode::new(1, 2)?,
        skipped: &[],
        draft: None,
    };
    let (width, height) = (FRAME.0 as usize, FRAME.1 as usize);
    let mut rgb = vec![0_u8; width * height * 3];
    for title in super::super::drawn_at(&mut overlay, &shown) {
        laid(&mut rgb, &title.sprite, width, height);
    }
    Ok(Picture(rgb))
}

/// `sprite` posé sur `rgb`, une toile de `width × height`.
#[expect(
    clippy::cast_possible_wrap,
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "des pixels d'un cadre 1080p, bornés avant usage"
)]
pub(super) fn laid(rgb: &mut [u8], sprite: &super::super::Sprite, width: usize, height: usize) {
    let [w, h] = sprite.size;
    let (left, top) = (sprite.origin.0 as i64, sprite.origin.1 as i64);
    for y in 0..h {
        for x in 0..w {
            let (fx, fy) = (left + x as i64, top + y as i64);
            if fx < 0 || fy < 0 || fx as usize >= width || fy as usize >= height {
                continue;
            }
            let src = &sprite.rgba[(y * w + x) * 4..(y * w + x) * 4 + 4];
            let at = (fy as usize * width + fx as usize) * 3;
            let keep = 255 - u16::from(src[3]);
            for channel in 0..3 {
                let under = u16::from(rgb[at + channel]);
                let mixed = u16::from(src[channel]) + under * keep / 255;
                rgb[at + channel] = u8::try_from(mixed.min(255)).unwrap_or(255);
            }
        }
    }
}

/// `picture` écrite en PNG sous le dossier que `SVAROG_OVERLAY_DUMP`
/// nomme, pour la regarder ; rien sans lui.
pub(super) fn dump(picture: &Picture, name: &str) -> Built<()> {
    let Some(dir) = std::env::var_os("SVAROG_OVERLAY_DUMP") else {
        return Ok(());
    };
    let file = fs::File::create(Path::new(&dir).join(format!("{name}.png")))?;
    let mut encoder = png::Encoder::new(std::io::BufWriter::new(file), FRAME.0, FRAME.1);
    encoder.set_color(png::ColorType::Rgb);
    encoder.set_depth(png::BitDepth::Eight);
    encoder.write_header()?.write_image_data(&picture.0)?;
    Ok(())
}
