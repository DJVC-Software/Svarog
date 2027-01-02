//! La vignette d'une transition (SV-444) : deux plans schématiques, A
//! sortant et B entrant, et la forme qui passe de l'un à l'autre. Au
//! repos, elle montre le milieu du mélange, où chaque forme se reconnaît ;
//! survolée, elle le joue en boucle.
//!
//! **Les plans prennent des teintes de la fenêtre** : A celle d'un clip
//! vidéo, B l'accent en fond. Rien n'est lu d'un média : la vignette
//! montre la forme, pas le montage.
//!
//! **Les lettres sont entières** (SV-466) : chacune se pose après les
//! plans, au milieu de ce qu'on voit du sien ([`Letter`]), et se tait s'il
//! n'en reste pas assez pour elle. Posées au milieu de leur plan, elles
//! étaient coupées par le volet qui passait dessus. La vignette prend la
//! largeur de sa colonne, pour que la seconde ne passe pas sous la barre
//! de défilement.
//!
//! **Un nom trop long s'abrège avec « … »** (principe 5 du guide) : celui
//! d'une transition d'extension (SV-552) n'est pas écrit pour la vignette ;
//! son survol le donne entier (`shapes.rs`).

use egui::text::{LayoutJob, TextWrapping};
use egui::{
    Align2, Color32, CornerRadius, FontId, Painter, Rect, Response, Sense, Stroke, StrokeKind, Ui,
    WidgetInfo, WidgetType, vec2,
};
use svarog_timeline::{TrackKind, TransitionKind};

use super::resemble::{Look, corner};
use super::sweep::sweep;
use crate::look::{ACCENT, ACCENT_DEEP};
use crate::window::style::{HOVER_EDGE, IDLE_EDGE, MUTED};
use crate::window::tile;

/// La plus grande vignette, en points : deux par rangée dans le panneau
/// de gauche, comme celles des textes.
pub(super) const TILE: [f32; 2] = [112.0, 64.0];
/// La hauteur du nom sous l'image.
const UNDER: f32 = 16.0;
/// La taille du nom, celle d'un détail (guide de design, § 4).
const NAMED: f32 = 11.0;
/// La taille des lettres A et B.
const LETTER: f32 = 16.0;
/// La place qu'il faut à une lettre pour se montrer entière.
const ROOM: [f32; 2] = [14.0, 18.0];
/// Les secondes d'un tour de l'animation survolée.
const LOOP: f64 = 1.4;
/// La progression montrée au repos.
const REST: f32 = 0.5;
/// Les colonnes et les rangées de la dissolution et des pixels.
const GRID: (u16, u16) = (8, 5);

/// Une lettre à poser : ce qu'on voit de son plan, et vrai pour l'entrant.
pub(super) type Letter = (Rect, bool);

/// La vignette de ce que `look` dessine, nommée `name`, large de
/// `width`, qui se glisse ; animée au survol.
pub(in crate::window) fn show(ui: &mut Ui, look: &Look, name: &str, width: f32) -> Response {
    let size = vec2(width, width * TILE[1] / TILE[0]);
    let (rect, response) = ui.allocate_exact_size(size, Sense::click_and_drag());
    response.widget_info(|| WidgetInfo::labeled(WidgetType::Button, ui.is_enabled(), name));
    let hovered = response.hovered();
    let edge = if hovered { HOVER_EDGE } else { IDLE_EDGE };
    let painter = ui.painter_at(rect);
    let fill = ui.visuals().extreme_bg_color;
    painter.rect(
        rect,
        CornerRadius::same(4),
        fill,
        Stroke::new(1.0, edge),
        StrokeKind::Inside,
    );
    let screen = Rect::from_min_max(rect.min, rect.max - vec2(0.0, UNDER)).shrink(4.0);
    let inside = painter.with_clip_rect(screen);
    let letters = picture(&inside, screen, look, progress(ui, hovered));
    for (seen, incoming) in letters {
        letter(&inside, seen.intersect(screen), incoming);
    }
    let ink = if hovered { ACCENT } else { MUTED };
    let under = Rect::from_min_max(rect.left_bottom() - vec2(0.0, UNDER), rect.right_bottom());
    let mut job = LayoutJob::simple_singleline(name.to_owned(), FontId::proportional(NAMED), ink);
    job.wrap = TextWrapping::truncate_at_width(under.width() - 6.0);
    let galley = ui.fonts_mut(|fonts| fonts.layout_job(job));
    let at = Align2::CENTER_CENTER.anchor_size(under.center(), galley.size());
    painter.galley(at.min, galley, ink);
    response
}

/// La progression montrée : le milieu au repos, un tour en boucle au
/// survol.
fn progress(ui: &Ui, hovered: bool) -> f32 {
    if !hovered {
        return REST;
    }
    ui.ctx().request_repaint();
    let time = ui.input(|input| input.time);
    #[expect(clippy::cast_possible_truncation, reason = "une fraction d'un tour")]
    let turn = ((time % LOOP) / LOOP) as f32;
    turn
}

/// La lettre du plan entrant ou sortant au milieu de `seen`, s'il y a la
/// place de la montrer entière.
fn letter(painter: &Painter, seen: Rect, incoming: bool) {
    if seen.width() < ROOM[0] || seen.height() < ROOM[1] {
        return;
    }
    let said = if incoming { "B" } else { "A" };
    let font = FontId::proportional(LETTER);
    painter.text(
        seen.center(),
        Align2::CENTER_CENTER,
        said,
        font,
        Color32::WHITE,
    );
}

/// Les deux plans, à la progression `p` de `look`, dans `screen` ; et
/// les lettres à poser dessus.
fn picture(painter: &Painter, screen: Rect, look: &Look, p: f32) -> Vec<Letter> {
    match look {
        Look::Core(kind) => core(painter, screen, kind, p),
        Look::Diagonal(from) => corner(painter, screen, (*from, true), p),
        Look::Corner(from) => corner(painter, screen, (*from, false), p),
    }
}

/// Les deux plans d'une forme du cœur ; une forme d'extension n'y vient
/// que par [`Look`], et se montre en fondu si elle y arrivait.
fn core(painter: &Painter, screen: Rect, kind: &TransitionKind, p: f32) -> Vec<Letter> {
    use TransitionKind as K;
    match kind {
        K::CrossFade | K::Blur | K::ZoomIn | K::Extension(_) => blend(painter, screen, kind, p),
        K::DipToBlack => dip(painter, screen, Color32::BLACK, p),
        K::DipToWhite => dip(painter, screen, Color32::WHITE, p),
        K::Dissolve | K::Pixelize => cells(painter, screen, kind, p),
        K::CircleOpen | K::CircleClose => circle(painter, screen, kind, p),
        K::WipeFromLeft
        | K::WipeFromRight
        | K::WipeFromTop
        | K::WipeFromBottom
        | K::SlideFromLeft
        | K::SlideFromRight
        | K::SlideFromTop
        | K::SlideFromBottom
        | K::PushFromLeft
        | K::PushFromRight
        | K::PushFromTop
        | K::PushFromBottom
        | K::CurtainHorizontal
        | K::CurtainVertical => sweep(painter, screen, kind, p),
    }
}

/// Un plan : `rect` dans la teinte de l'entrant si `incoming`, du sortant
/// sinon, à l'opacité `alpha`. Sa lettre se pose après ([`letter`]).
pub(super) fn plan(painter: &Painter, rect: Rect, incoming: bool, alpha: f32) {
    let fill = if incoming {
        ACCENT_DEEP
    } else {
        tile::fill(TrackKind::Video)
    };
    painter.rect_filled(rect, 0.0, fill.gamma_multiply(alpha));
}

/// Les fondus qui mêlent les deux plans : enchaîné, flou (le sortant
/// dédoublé), zoom (le sortant grossi). Une lettre, celle du plan qui
/// domine : deux lettres mêlées n'en font aucune.
fn blend(painter: &Painter, screen: Rect, kind: &TransitionKind, p: f32) -> Vec<Letter> {
    plan(painter, screen, true, 1.0);
    match kind {
        TransitionKind::Blur => {
            let spread = 8.0 * p;
            for dx in [-spread, 0.0, spread] {
                plan(
                    painter,
                    screen.translate(vec2(dx, 0.0)),
                    false,
                    (1.0 - p) / 2.0,
                );
            }
        }
        TransitionKind::ZoomIn => {
            let grown = Rect::from_center_size(screen.center(), screen.size() * (1.0 + p));
            plan(painter, grown, false, 1.0 - p);
        }
        _ => plan(painter, screen, false, 1.0 - p),
    }
    vec![(screen, p >= 0.5)]
}

/// Le passage par `through` : le sortant s'y éteint, l'entrant en sort ;
/// sa lettre se tait quand le voile la couvre.
fn dip(painter: &Painter, screen: Rect, through: Color32, p: f32) -> Vec<Letter> {
    let (incoming, veil) = if p < 0.5 {
        (false, p * 2.0)
    } else {
        (true, (1.0 - p) * 2.0)
    };
    plan(painter, screen, incoming, 1.0);
    painter.rect_filled(screen, 0.0, through.gamma_multiply(veil));
    if veil > 0.5 {
        return Vec::new();
    }
    vec![(screen, incoming)]
}

/// Les cases : la dissolution gagne case par case dans un ordre mêlé ;
/// les pixels grossissent jusqu'au milieu, puis rapetissent sur l'entrant.
fn cells(painter: &Painter, screen: Rect, kind: &TransitionKind, p: f32) -> Vec<Letter> {
    let (columns, rows) = GRID;
    let count = columns * rows;
    let size = vec2(
        screen.width() / f32::from(columns),
        screen.height() / f32::from(rows),
    );
    let pixelated = *kind == TransitionKind::Pixelize;
    plan(painter, screen, pixelated && p >= 0.5, 1.0);
    let coarse = 1.0 - (2.0 * p - 1.0).abs();
    for index in 0..count {
        let (column, row) = (index % columns, index / columns);
        let corner = screen.min + vec2(f32::from(column), f32::from(row)) * size;
        let cell = Rect::from_min_size(corner, size);
        if pixelated {
            let shade = if (column + row) % 2 == 0 { 0.35 } else { 0.0 };
            painter.rect_filled(cell, 0.0, Color32::BLACK.gamma_multiply(shade * coarse));
        } else if f32::from((index * 37) % count) < p * f32::from(count) {
            // 37 est premier avec 40 : chaque case a son rang, dans le désordre.
            painter.rect_filled(cell, 0.0, ACCENT_DEEP);
        }
    }
    vec![(screen, p >= 0.5)]
}

/// Le cercle : l'entrant dans un disque qui grandit, ou le sortant dans un
/// disque qui se resserre. La lettre du milieu est celle du disque, s'il
/// est assez grand pour elle.
fn circle(painter: &Painter, screen: Rect, kind: &TransitionKind, p: f32) -> Vec<Letter> {
    let opening = *kind == TransitionKind::CircleOpen;
    plan(painter, screen, !opening, 1.0);
    let reach = screen.size().length() / 2.0;
    let radius = if opening {
        p * reach
    } else {
        (1.0 - p) * reach
    };
    let fill = if opening {
        ACCENT_DEEP
    } else {
        tile::fill(TrackKind::Video)
    };
    painter.circle_filled(screen.center(), radius, fill);
    let disc = radius >= ROOM[1];
    vec![(screen, opening == disc)]
}
