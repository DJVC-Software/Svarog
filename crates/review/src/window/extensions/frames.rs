//! Le bloc `frames` d'un panneau d'extension (SV-536, ADR 0024) : des
//! vignettes côte à côte, chacune l'image d'un clip sous la tête de
//! lecture de la fenêtre, tirée de l'album comme la bande de la timeline.
//!
//! **Rien ne vient de l'extension que le nom du clip** : la fenêtre le
//! cherche dans sa scène, calcule l'instant de sa source sous la tête, et
//! demande l'image à l'album. L'instant est arrondi à la demi-seconde
//! d'en dessous : en lecture, l'album ne reçoit pas une demande par image
//! et par angle.
//!
//! **Une vignette est un bouton** : au clic, ou à sa touche (1 à 9, sans
//! modificateur, jamais sous un champ de texte), elle appelle son outil,
//! au même régime qu'un bouton de `buttons`.

use egui::{
    Align2, Color32, CornerRadius, FontId, FontSelection, Key, Modifiers, Rect, Sense, Stroke,
    StrokeKind, TextWrapMode, Ui, WidgetInfo, WidgetText, WidgetType, pos2, vec2,
};
use svarog_timeline::Timecode;

use super::blocks::Ready;
use crate::album::Album;
use crate::domain::{Block as Clip, Glance, Scene};
use crate::extension::{Frame, Request};
use crate::look::ACCENT;
use crate::window::style::{self, HOVER_EDGE, IDLE_EDGE, MUTED};

/// La plus petite vignette : deux tiennent côte à côte dans le panneau de
/// gauche à sa largeur d'ouverture.
const NARROWEST: f32 = 96.0;
/// L'écart entre deux vignettes : la grille de 4 points.
const GAP: f32 = 8.0;
/// La hauteur de la ligne du libellé, sous l'image.
const LINE: f32 = 20.0;
/// Le fond d'une case sans image : celui de la scène.
const CASE: Color32 = Color32::from_gray(18);
/// Les touches 1 à 9, dans l'ordre.
const DIGITS: [Key; 9] = [
    Key::Num1,
    Key::Num2,
    Key::Num3,
    Key::Num4,
    Key::Num5,
    Key::Num6,
    Key::Num7,
    Key::Num8,
    Key::Num9,
];

/// Ce que la fenêtre montre, pour dessiner l'image d'un clip : son album,
/// sa scène si un projet est lu, et sa tête de lecture.
#[derive(Clone, Copy)]
pub(in crate::window) struct Looking<'a> {
    pub(in crate::window) album: &'a Album,
    pub(in crate::window) scene: Option<&'a Scene>,
    pub(in crate::window) playhead: Timecode,
}

/// Les vignettes en rangées ; l'appel de celle qu'on clique ou dont on
/// presse la touche.
pub(super) fn show(
    ui: &mut Ui,
    frames: &[Frame],
    ready: &Ready<'_>,
    looking: &Looking<'_>,
) -> Option<Request> {
    let mut asked = keyed(ui, frames, ready);
    let width = ui.available_width();
    let columns = columns(width, frames.len());
    #[expect(clippy::cast_precision_loss, reason = "neuf colonnes au plus")]
    let side = (width - GAP * (columns as f32 - 1.0)) / columns as f32;
    for row in frames.chunks(columns) {
        ui.horizontal(|ui| {
            ui.spacing_mut().item_spacing.x = GAP;
            for frame in row {
                if tile(ui, frame, side, (ready, looking)) {
                    asked = Some(request(frame));
                }
            }
        });
        ui.add_space(GAP);
    }
    asked
}

/// Combien de vignettes tiennent côte à côte dans `width`, entre une et
/// `count`.
fn columns(width: f32, count: usize) -> usize {
    let fit = ((width + GAP) / (NARROWEST + GAP)).floor();
    #[expect(
        clippy::cast_possible_truncation,
        clippy::cast_sign_loss,
        reason = "un compte positif et petit, arrondi"
    )]
    let fit = fit.max(1.0) as usize;
    fit.min(count.max(1))
}

/// L'appel de la vignette dont la touche vient d'être pressée.
fn keyed(ui: &Ui, frames: &[Frame], ready: &Ready<'_>) -> Option<Request> {
    if !ready.idle || ui.ctx().text_edit_focused() {
        return None;
    }
    frames.iter().find_map(|frame| {
        let key = DIGITS[usize::from(frame.key?.checked_sub(1)?)];
        let pressed = ui.input_mut(|input| input.consume_key(Modifiers::NONE, key));
        (pressed && known(frame, ready)).then(|| request(frame))
    })
}

fn known(frame: &Frame, ready: &Ready<'_>) -> bool {
    ready
        .tools
        .iter()
        .any(|tool| tool.name == frame.action.tool)
}

fn request(frame: &Frame) -> Request {
    Request {
        tool: frame.action.tool.clone(),
        arguments: frame.action.arguments.clone(),
    }
}

/// Une vignette de largeur `side` : l'image, puis son libellé ; vrai si
/// elle est cliquée. Tout est peint, et la vignette se lit comme un
/// bouton : son libellé n'est écrit qu'une fois pour l'accessibilité.
fn tile(
    ui: &mut Ui,
    frame: &Frame,
    side: f32,
    (ready, looking): (&Ready<'_>, &Looking<'_>),
) -> bool {
    let live = ready.idle && known(frame, ready);
    let ratio = looking.scene.map_or(16.0 / 9.0, aspect);
    let case = vec2(side, side / ratio);
    let sense = if live { Sense::click() } else { Sense::hover() };
    let (rect, response) = ui.allocate_exact_size(vec2(side, case.y + LINE), sense);
    let said = caption(frame);
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, live, &said));
    let image = Rect::from_min_size(rect.min, case);
    let clip = looking.scene.and_then(|scene| find(scene, &frame.clip_id));
    let told = picture(ui, image, clip, looking);
    let edge = if frame.chosen {
        Stroke::new(2.0, ACCENT)
    } else if response.hovered() && live {
        Stroke::new(1.0, HOVER_EDGE)
    } else {
        Stroke::new(1.0, IDLE_EDGE)
    };
    framed(ui, image, edge, told);
    let below = Rect::from_min_max(pos2(rect.left(), image.bottom() + 4.0), rect.max);
    written(ui, below, &said, live);
    let why = if known(frame, ready) {
        "Un appel est en cours."
    } else {
        "L'extension ne publie pas cet outil."
    };
    let response = response.on_hover_text(&said);
    if live {
        response.clicked()
    } else {
        response.on_hover_text(why).clicked()
    }
}

/// Le trait `edge` autour de `image`, et ce que la case dit à la place
/// d'une image qu'elle n'a pas.
fn framed(ui: &Ui, image: Rect, edge: Stroke, told: Option<&str>) {
    let painter = ui.painter();
    painter.rect_stroke(image, CornerRadius::same(4), edge, StrokeKind::Inside);
    if let Some(told) = told {
        let font = FontId::proportional(style::DETAIL);
        painter.text(image.center(), Align2::CENTER_CENTER, told, font, MUTED);
    }
}

/// Le libellé `said` dans `below`, abrégé avec « … » s'il est trop long ;
/// le survol le donne entier.
fn written(ui: &Ui, below: Rect, said: &str, live: bool) {
    let color = if live {
        ui.visuals().text_color()
    } else {
        ui.visuals().text_color().gamma_multiply(0.4)
    };
    let galley = WidgetText::from(said).into_galley(
        ui,
        Some(TextWrapMode::Truncate),
        below.width(),
        FontSelection::Default,
    );
    ui.painter().galley(below.min, galley, color);
}

/// Ce qui s'écrit sous l'image : la touche, le libellé, et « à l'antenne »
/// pour la vignette marquée, que la couleur seule ne dirait pas.
fn caption(frame: &Frame) -> String {
    let key = frame.key.map(|key| format!("{key} · ")).unwrap_or_default();
    let chosen = if frame.chosen { " · à l'antenne" } else { "" };
    format!("{key}{}{chosen}", frame.action.label)
}

/// L'image du clip dans `image`, s'il en a une sous la tête de lecture ;
/// sinon ce que la case dit à sa place.
fn picture(
    ui: &Ui,
    image: Rect,
    clip: Option<&Clip>,
    looking: &Looking<'_>,
) -> Option<&'static str> {
    let painter = ui.painter();
    painter.rect_filled(image, CornerRadius::same(4), CASE);
    let Some(clip) = clip else {
        return Some("clip absent");
    };
    let (Some(media), Some(at)) = (&clip.media, glanced(clip, looking.playhead)) else {
        return Some("hors du plan");
    };
    let glance = Glance::Still {
        media: media.clone(),
        at,
    };
    let texture = looking.album.still(ui.ctx(), &glance)?;
    let uv = Rect::from_min_max(pos2(0.0, 0.0), pos2(1.0, 1.0));
    painter.image(
        texture.id(),
        fit(image, texture.size_vec2()),
        uv,
        Color32::WHITE,
    );
    None
}

/// Le clip `id` de la scène, sur quelque piste qu'il soit.
fn find<'a>(scene: &'a Scene, id: &str) -> Option<&'a Clip> {
    scene
        .lanes()
        .iter()
        .flat_map(|lane| lane.clips.items())
        .find(|clip| clip.id.0 == id)
}

/// L'instant de la source de `clip` sous `playhead`, vitesse comprise,
/// arrondi à la demi-seconde d'en dessous sans passer sous le début de ce
/// que le clip joue ; `None` hors du clip.
pub(super) fn glanced(clip: &Clip, playhead: Timecode) -> Option<Timecode> {
    if !clip.span.contains(playhead) {
        return None;
    }
    let (source, speed) = (clip.source?, clip.speed?);
    let played = playhead.checked_sub(clip.span.start()).ok()?;
    let at = source
        .start()
        .checked_add(played.checked_mul_ratio(speed).ok()?)
        .ok()?;
    // ⌊2·n / d⌋ demi-secondes ; 2·n et d tiennent dans un i128.
    let halves = (2 * i128::from(at.num())).div_euclid(i128::from(at.den().get()));
    let floored = Timecode::new(i64::try_from(halves).ok()?, 2).ok()?;
    Some(floored.max(source.start()))
}

/// Le rapport largeur sur hauteur de l'image du projet.
fn aspect(scene: &Scene) -> f32 {
    let resolution = scene.facts().resolution;
    #[expect(clippy::cast_precision_loss, reason = "des pixels d'écran")]
    let ratio = resolution.width as f32 / resolution.height.max(1) as f32;
    if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        16.0 / 9.0
    }
}

/// Le plus grand rectangle de `case` au rapport de `size`, centré.
fn fit(case: Rect, size: egui::Vec2) -> Rect {
    let ratio = size.x / size.y.max(1.0);
    let width = case.width().min(case.height() * ratio);
    Rect::from_center_size(case.center(), vec2(width, width / ratio))
}
